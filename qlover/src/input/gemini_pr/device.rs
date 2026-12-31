//! Gemini PR devices read through [`serialport`].

#[cfg(test)]
mod test;

use std::{io, path::Path, time::Duration};

use serialport::{SerialPort, SerialPortType};

use super::PacketReader;
use crate::input::{ConnectError, DeviceEvent, DeviceInfo, DeviceLink, link::EventSender};

/// Speed that devices are opened at, as Plover's default.
///
/// USB devices ignore it.
const BAUD_RATE: u32 = 9600;

/// Longest wait for a byte before the thread checks whether its [`DeviceLink`] is gone.
const READ_TIMEOUT: Duration = Duration::from_millis(500);

/// Returns the devices at the USB serial ports, whatever they are.
pub fn ports() -> Vec<DeviceInfo> {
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
        // macOS lists each port twice, and opening this one waits for a carrier.
        .filter(|p| !p.port_name.starts_with("/dev/tty."))
        .filter_map(|p| match p.port_type {
            SerialPortType::UsbPort(usb) => Some(describe(p.port_name, usb.product)),
            _ => None,
        })
        .collect()
}

/// Returns the device at a serial port, by its product name if it has one.
fn describe(port: String, product: Option<String>) -> DeviceInfo {
    let mut device = DeviceInfo::serial_port(&port);
    // macOS writes the spaces of a name as underscores.
    let product = product.map(|name| name.replace('_', " ").trim().to_owned());
    if let Some(name) = product.filter(|name| !name.is_empty()) {
        device.name = name;
    }
    device
}

/// Returns whether the system lists a serial port, on any bus.
fn is_listed(name: &str) -> bool {
    let ports = serialport::available_ports().unwrap_or_default();
    ports.iter().any(|p| p.port_name.eq_ignore_ascii_case(name))
}

/// Opens the serial port of a device, and spawns a thread that reads it.
///
/// # Errors
///
/// Returns a [`ConnectError`] if there is no such port, or opening it fails.
pub fn open(device: &DeviceInfo) -> Result<DeviceLink, ConnectError> {
    open_at(device, BAUD_RATE)
}

/// Opens the serial port of a device at a speed, and spawns a thread that reads it.
fn open_at(device: &DeviceInfo, baud_rate: u32) -> Result<DeviceLink, ConnectError> {
    let name = &device.path;
    let mut port = serialport::new(name, baud_rate)
        .timeout(READ_TIMEOUT)
        .open()
        .map_err(|e| match e.kind {
            serialport::ErrorKind::Io(io::ErrorKind::NotFound) => ConnectError::NotFound,
            // A port that another program uses fails with the same error.
            serialport::ErrorKind::NoDevice if cfg!(windows) && !is_listed(name) => {
                ConnectError::NotFound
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
    Ok(DeviceLink::spawn(device.clone(), move |events| {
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
