//! Commands sent to a running qlover from outside, as by Plover's `plover_send_command`.

#[cfg(test)]
mod test;

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    sync::mpsc,
    thread,
};

use interprocess::local_socket::{GenericFilePath, ListenerOptions, Name, Stream, prelude::*};

/// Longest command in bytes.
const MAX_LENGTH: u64 = 64 * 1024;

/// Receives the commands that [`send`] sends.
#[derive(Debug)]
pub struct Remote {
    /// Commands from the thread that listens.
    commands: mpsc::Receiver<String>,
}

/// Name of the listener that [`send`] reaches.
const COMMANDS: &str = "qlover";

/// Returns the name of the socket of a listener for a configuration directory.
fn socket_name(dir: &Path, listener: &str) -> io::Result<Name<'static>> {
    #[cfg(unix)]
    let path = dir.join(format!("{listener}.sock"));
    #[cfg(windows)]
    let path = {
        use std::hash::{Hash, Hasher};

        let mut hasher = rustc_hash::FxHasher::default();
        dir.canonicalize()?.hash(&mut hasher);
        format!(r"\\.\pipe\{listener}-{:x}", hasher.finish())
    };
    path.to_fs_name::<GenericFilePath>()
}

impl Remote {
    /// Starts to listen for commands on a thread, which runs until the program ends.
    ///
    /// Each configuration directory has one listener.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] of the kind [`AddrInUse`](io::ErrorKind::AddrInUse) if another
    /// qlover listens for the directory, or another one if the platform refuses.
    pub fn listen(dir: &Path) -> io::Result<Self> {
        Self::listen_as(dir, COMMANDS)
    }

    /// Starts to listen as [`listen`](Self::listen) does, for what [`send_to`] sends to a name.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`listen`](Self::listen), for listeners of the same name.
    pub fn listen_as(dir: &Path, listener: &str) -> io::Result<Self> {
        let name = socket_name(dir, listener)?;
        if Stream::connect(name.clone()).is_ok() {
            return Err(io::ErrorKind::AddrInUse.into());
        }
        let listener = ListenerOptions::new()
            .name(name)
            // Without an answer, the file is left from a qlover that ended.
            .try_overwrite(true)
            .create_sync()?;
        let (tx, commands) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut line = String::new();
                let read = stream.and_then(|s| {
                    let mut reader = BufReader::new(s.take(MAX_LENGTH));
                    reader.read_line(&mut line)
                });
                let command = line.trim();
                match read {
                    // Another program that looks for a listener sends nothing.
                    Ok(_) if command.is_empty() => {}
                    Ok(_) if tx.send(command.to_owned()).is_err() => return,
                    Ok(_) => {}
                    Err(e) => log::error!("cannot read a command sent: {e}"),
                }
            }
        });
        Ok(Self { commands })
    }

    /// Starts to listen as [`listen`](Self::listen) does, or logs why it cannot.
    pub fn listen_or_log(dir: &Path) -> Option<Self> {
        match Self::listen(dir) {
            Ok(remote) => Some(remote),
            // A directory that does not exist yet has no configuration either.
            Err(e) if matches!(e.kind(), io::ErrorKind::AddrInUse | io::ErrorKind::NotFound) => {
                log::info!("send-command does not reach this qlover: {e}");
                None
            }
            Err(e) => {
                log::warn!("send-command does not work: {e}");
                None
            }
        }
    }

    /// Returns the commands received since the last call.
    pub fn commands(&self) -> mpsc::TryIter<'_, String> {
        self.commands.try_iter()
    }
}

/// Sends a command, such as `lookup` for `{PLOVER:lookup}`, to the qlover that listens for a
/// configuration directory.
///
/// # Errors
///
/// Returns an [`io::Error`] if none listens.
pub fn send(dir: &Path, command: &str) -> io::Result<()> {
    send_to(dir, COMMANDS, command)
}

/// Sends a command as [`send`] does, to the listener of a name.
///
/// # Errors
///
/// Returns an [`io::Error`] if none of that name listens.
pub fn send_to(dir: &Path, listener: &str, command: &str) -> io::Result<()> {
    let mut stream = Stream::connect(socket_name(dir, listener)?)?;
    stream.write_all(format!("{command}\n").as_bytes())?;
    stream.flush()
}
