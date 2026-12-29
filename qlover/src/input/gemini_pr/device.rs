//! Gemini PR devices read through [`serialport`].

#[cfg(test)]
mod test;

use std::{io, path::Path, time::Duration};

use serialport::{SerialPort, SerialPortType};

use super::PacketReader;
use crate::input::{ConnectError, DeviceEvent, DeviceInfo, DeviceLink, Machine, link::EventSender};

/// Speed that devices are opened at, as Plover's default.
///
/// USB devices ignore it.
const BAUD_RATE: u32 = 9600;

/// Longest wait for a byte before the thread checks whether its [`DeviceLink`] is gone.
const READ_TIMEOUT: Duration = Duration::from_millis(500);

/// Returns the names of the USB serial ports.
pub fn ports() -> Vec<String> {
    // `serialport` panics without the directory, as in a container.
    if cfg!(target_os = "linux") && !Path::new("/sys/class/tty").is_dir() {
        return Vec::new();
    }
    let ports = serialport::available_ports().unwrap_or_else(|e| {
        log::warn!("failed to list serial ports: {e}");
        Vec::new()
    });
    ports
        .into_iter()
        .filter(|p| matches!(p.port_type, SerialPortType::UsbPort(_)))
        .map(|p| p.port_name)
        // macOS lists each port twice, and opening this one waits for a carrier.
        .filter(|name| !name.starts_with("/dev/tty."))
        .collect()
}

/// Returns what a user can pick as the port: `None` for the only one, each of [`ports`], and the
/// current one even if it is not plugged in.
pub fn port_choices(current: Option<&str>) -> Vec<Option<String>> {
    choices_among(ports(), current)
}

/// Returns the [`port_choices`] when some ports are plugged in.
fn choices_among(mut ports: Vec<String>, current: Option<&str>) -> Vec<Option<String>> {
    if let Some(current) = current
        && ports.iter().all(|p| p != current)
    {
        ports.push(current.to_owned());
    }
    std::iter::once(None)
        .chain(ports.into_iter().map(Some))
        .collect()
}

/// Opens a serial port by its name, or the only USB one if `None`, and spawns a thread that reads
/// it.
///
/// # Errors
///
/// Returns a [`ConnectError`] if there is no port, more than one to choose from, or opening it
/// fails.
pub fn open(port: Option<&str>) -> Result<DeviceLink, ConnectError> {
    let name = match port {
        Some(name) => name.to_owned(),
        None => match ports().as_slice() {
            [] => return Err(ConnectError::NotFound(Machine::GeminiPr)),
            [name] => name.clone(),
            names => {
                return Err(ConnectError::Failed(format!(
                    "several serial ports, pick one in the settings: {}",
                    names.join(", ")
                )));
            }
        },
    };
    open_at(&name, BAUD_RATE)
}

/// Opens a serial port by its name at a speed, and spawns a thread that reads it.
fn open_at(name: &str, baud_rate: u32) -> Result<DeviceLink, ConnectError> {
    let mut port = serialport::new(name, baud_rate)
        .timeout(READ_TIMEOUT)
        .open()
        .map_err(|e| match e.kind {
            serialport::ErrorKind::Io(io::ErrorKind::NotFound) => {
                ConnectError::NotFound(Machine::GeminiPr)
            }
            // Elsewhere, this means that another program uses the port.
            serialport::ErrorKind::NoDevice if cfg!(windows) => {
                ConnectError::NotFound(Machine::GeminiPr)
            }
            #[cfg(target_os = "linux")]
            serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied) => {
                ConnectError::Denied(crate::permission::serial_port(name))
            }
            _ => ConnectError::Failed(format!("cannot open {name}: {e}")),
        })?;
    // Some boards send nothing until the host is ready.
    if let Err(e) = port.write_data_terminal_ready(true) {
        log::warn!("failed to signal {name}: {e}");
    }
    let device = DeviceInfo {
        machine: Machine::GeminiPr,
        name: name.to_owned(),
    };
    Ok(DeviceLink::spawn(device, move |events| {
        read_loop(port.as_mut(), events)
    }))
}

/// Sends the chords of a serial port as [`DeviceEvent::Chord`].
///
/// Returns when the [`DeviceLink`] is dropped or reading fails.
fn read_loop(port: &mut dyn SerialPort, events: &EventSender) -> io::Result<()> {
    let mut reader = PacketReader::default();
    let mut buf = [0; 64];
    while events.is_alive() {
        let n = match port.read(&mut buf) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e),
        };
        for keys in buf[..n].iter().filter_map(|&b| reader.push(b)) {
            events.send(DeviceEvent::Chord(keys));
        }
    }
    Ok(())
}
