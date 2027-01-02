//! Devices at serial ports, read through [`serialport`].

#[cfg(test)]
mod test;

use std::{
    collections::BTreeMap,
    io,
    num::NonZeroU32,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use serialport::{SerialPort, SerialPortType};

use crate::input::{
    ConnectError, DeviceEvent, DeviceInfo, DeviceLink, Machine, gemini_pr, link::EventSender,
    passport, plover_hid::Bitmask, procat, stentura, tx_bolt,
};

/// Ports that a thread has open, each with the [`EventSender`] of the thread.
static OPEN_PORTS: Mutex<BTreeMap<String, EventSender>> = Mutex::new(BTreeMap::new());

/// Returns the speed that the devices of a [`Machine`] are opened at, as Plover's default.
///
/// USB devices ignore it.
fn baud_rate(machine: Machine) -> u32 {
    match machine {
        Machine::Passport => 38400,
        _ => 9600,
    }
}

/// Returns the longest wait for a byte of a [`Machine`], after which its device counts as silent.
///
/// The thread also checks by then whether its [`DeviceLink`] is gone.
fn read_timeout(machine: Machine) -> Duration {
    Duration::from_millis(match machine {
        // Silence ends a chord of TX Bolt, as in Plover.
        Machine::TxBolt | Machine::Stentura => 100,
        _ => 500,
    })
}

/// Returns the devices at the USB serial ports, whatever they are, as those of a [`Machine`].
pub(super) fn ports(machine: Machine) -> Vec<DeviceInfo> {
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
            SerialPortType::UsbPort(usb) => Some(describe(machine, p.port_name, usb.product)),
            _ => None,
        })
        .collect()
}

/// Returns the device at a serial port, by its product name if it has one.
fn describe(machine: Machine, port: String, product: Option<String>) -> DeviceInfo {
    let mut device = DeviceInfo::serial_port(machine, &port);
    // Some names have underscores in place of spaces.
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

/// Opens the serial port of a device at a speed, or else at that of its [`Machine`], and spawns a
/// thread that reads it.
///
/// # Errors
///
/// Returns a [`ConnectError`] if there is no such port, or opening it fails.
pub(super) fn open(
    device: &DeviceInfo,
    speed: Option<NonZeroU32>,
) -> Result<DeviceLink, ConnectError> {
    open_at(
        device,
        speed.map_or(baud_rate(device.machine), NonZeroU32::get),
    )
}

/// Opens the serial port of a device at a speed, and spawns a thread that reads it.
fn open_at(device: &DeviceInfo, baud_rate: u32) -> Result<DeviceLink, ConnectError> {
    let name = &device.path;
    // Its thread takes a moment to close it, as when the user picks another protocol.
    if open_ports().get(name).is_some_and(|last| !last.is_alive()) {
        return Err(ConnectError::NotFound);
    }
    let mut port = serialport::new(name, baud_rate)
        .timeout(read_timeout(device.machine))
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
    let machine = device.machine;
    let name = name.clone();
    Ok(DeviceLink::spawn(device.clone(), move |events| {
        // Locals drop in reverse, so the port closes before it leaves `OPEN_PORTS`.
        let _open = OpenPort::new(name, events);
        let mut port = port;
        read_loop(machine, port.as_mut(), events)
    }))
}

/// Returns [`OPEN_PORTS`].
fn open_ports() -> MutexGuard<'static, BTreeMap<String, EventSender>> {
    OPEN_PORTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Entry of [`OPEN_PORTS`], which lasts until this is dropped.
struct OpenPort(String);

impl OpenPort {
    /// Adds a port by its name, with the [`EventSender`] of the thread that has it open.
    fn new(name: String, events: &EventSender) -> Self {
        open_ports().insert(name.clone(), events.clone());
        Self(name)
    }
}

impl Drop for OpenPort {
    fn drop(&mut self) {
        open_ports().remove(&self.0);
    }
}

/// Sends the chords of a [`Machine`] at a serial port as [`DeviceEvent::Chord`].
///
/// Returns when the [`DeviceLink`] is dropped or reading fails.
fn read_loop(machine: Machine, port: &mut dyn SerialPort, events: &EventSender) -> io::Result<()> {
    match machine {
        Machine::TxBolt => {
            let mut reader = tx_bolt::PacketReader::default();
            read_bytes(port, events, |byte| match byte {
                Some(byte) => reader.push(byte),
                None => reader.finish(),
            })
        }
        Machine::Passport => {
            let mut reader = passport::PacketReader::default();
            read_bytes(port, events, |byte| reader.push(byte?))
        }
        Machine::Procat => {
            let mut reader = procat::PacketReader::default();
            read_bytes(port, events, |byte| {
                if byte.is_none() {
                    reader.reset();
                }
                reader.push(byte?)
            })
        }
        Machine::Stentura => stentura::read_chords(
            port,
            || events.is_alive(),
            |keys| events.send(DeviceEvent::Chord(keys)),
        ),
        Machine::GeminiPr | Machine::PloverHid | Machine::Keyboard => {
            let mut reader = gemini_pr::PacketReader::default();
            read_bytes(port, events, |byte| reader.push(byte?))
        }
    }
}

/// Sends the chords that a function makes of the bytes of a serial port, which it takes one by one,
/// with `None` for silence.
fn read_bytes(
    port: &mut dyn SerialPort,
    events: &EventSender,
    mut push: impl FnMut(Option<u8>) -> Option<Bitmask>,
) -> io::Result<()> {
    let mut buf = [0; 64];
    let mut send = |byte| {
        if let Some(keys) = push(byte) {
            events.send(DeviceEvent::Chord(keys));
        }
    };
    while events.is_alive() {
        match port.read(&mut buf) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => buf[..n].iter().for_each(|&byte| send(Some(byte))),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => send(None),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
