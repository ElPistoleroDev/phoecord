//! Talking to real phones over ADB, without Google's tools.
//!
//! Only one program can hold a phone's USB. So when an ADB server runs on this computer (Android
//! Studio, somebody's own `adb`), it is asked for its phones (`server.rs`); that also brings
//! emulators and phones on the network. Otherwise the phone is opened over USB (`usb.rs`) and
//! spoken to in ADB's own messages (`link.rs`). Nothing is started or installed for it.
//!
//! Of the services of a phone only `exec:` is used: a command, its input and its output, raw.

mod key;
mod link;
mod server;
mod usb;

use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::Problem;
use crate::phone::{Cancel, Found, Phone, PhoneId, Phones};

/// How often a wait looks whether it was cancelled.
const TICK: Duration = Duration::from_millis(250);

/// The phones of this computer.
#[derive(Debug, Clone)]
pub struct Adb {
    key: PathBuf,
    server: SocketAddr,
}

impl Adb {
    /// `folder` is where the key is kept that phones know this computer by. It is not the key the
    /// APKs are signed with, and losing it only means to be asked on the phone again.
    pub fn new(folder: &Path) -> Self {
        Self {
            key: folder.join("adb-key.der"),
            server: (Ipv4Addr::LOCALHOST, 5037).into(),
        }
    }

    /// Keeps one line about the last phone for a bug report, next to the key: which way it was
    /// opened. It has no serial number in it.
    fn note(&self, way: &str) {
        let line = format!("PhoeCord {}: {way}\n", env!("CARGO_PKG_VERSION"));
        // Nothing depends on it.
        let _ = std::fs::create_dir_all(self.key.parent().unwrap_or(Path::new("")));
        let _ = std::fs::write(self.key.with_file_name("last-connection.txt"), line);
    }
}

impl Phones for Adb {
    fn list(&self) -> Result<Vec<Found>, Problem> {
        // No server is the usual case, and one that does not answer holds no phone we can use.
        let mut found = server::list(self.server).unwrap_or_default();
        if found.is_empty() {
            found = usb::list()?;
        }
        Ok(found)
    }

    fn open(&self, id: &PhoneId, cancel: &Cancel) -> Result<Box<dyn Phone>, Problem> {
        match id {
            PhoneId::Server(serial) => {
                self.note("an ADB server");
                Ok(Box::new(server::Remote::new(self.server, serial)))
            }
            PhoneId::Usb { port, serial } => {
                let key = key::Key::open_or_make(&self.key).map_err(|e| Problem::file(&e))?;
                let mut way = String::new();
                let wire = usb::open(port, serial, &mut way);
                if let Err(problem) = &wire {
                    way = format!("not opened, {problem:?}; {way}");
                }
                self.note(&way);
                let wire = wire?;
                Ok(Box::new(link::Link::connect(wire, &key, cancel)?))
            }
        }
    }
}

fn cancelled() -> io::Error {
    io::Error::other("cancelled")
}

/// Repeats `attempt`, which gives up by itself after about a [`TICK`], until it moves some bytes,
/// fails for good, or `patience` is over.
fn wait(
    patience: Duration,
    cancel: Option<&Cancel>,
    mut attempt: impl FnMut() -> io::Result<usize>,
) -> io::Result<usize> {
    let start = Instant::now();
    loop {
        if cancel.is_some_and(Cancel::is_cancelled) {
            return Err(cancelled());
        }
        match attempt() {
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                if start.elapsed() >= patience {
                    let text = "the phone does not answer";
                    return Err(io::Error::new(ErrorKind::TimedOut, text));
                }
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_the_way_without_the_serial_number() {
        let dir = tempfile::tempdir().unwrap();
        let adb = Adb::new(&dir.path().join("android"));
        let note = || std::fs::read_to_string(dir.path().join("android/last-connection.txt"));
        let id = PhoneId::Server("R5CX1234567".into());
        assert!(adb.open(&id, &Cancel::default()).is_ok());
        assert!(note().unwrap().ends_with(": an ADB server\n"));
        let id = PhoneId::Usb {
            port: "nowhere/1".into(),
            serial: "R5CX1234567".into(),
        };
        assert!(adb.open(&id, &Cancel::default()).is_err());
        let note = note().unwrap();
        assert!(note.contains("not opened"), "{note}");
        assert!(!note.contains("R5CX1234567"), "{note}");
    }

    /// Only looks at what is connected to this computer; it opens nothing.
    #[test]
    #[ignore = "depends on the computer it runs on"]
    fn lists_the_phones_of_this_computer() {
        let dir = tempfile::tempdir().unwrap();
        println!("{:#?}", Adb::new(dir.path()).list().unwrap());
    }
}
