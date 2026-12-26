//! The phone as the steps see it. The real one is behind ADB (`crate::adb`), the tests have a
//! made-up one.

use std::fmt;
use std::io::{self, Read, Write};
use std::sync::Mutex;

use crate::Problem;
use crate::command::Command;

/// How a phone on the list is reached again.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PhoneId {
    /// Through the ADB server that runs on this computer, by its serial number there.
    Server(String),
    /// Straight over USB: the port it is in, and its serial number if it tells one.
    Usb { port: String, serial: String },
}

impl fmt::Display for PhoneId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Server(serial) => f.write_str(serial),
            Self::Usb { port, serial } if serial.is_empty() => f.write_str(port),
            Self::Usb { serial, .. } => f.write_str(serial),
        }
    }
}

/// A phone that is connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: PhoneId,
    /// What it calls itself; may be empty.
    pub name: String,
    /// It is known already that the user has not allowed this computer on the phone.
    pub unauthorized: bool,
}

/// Whether the user stopped the work. It cannot be stopped while [`Cancel::hold`] is on: from the
/// moment Discord is removed until PhoeCord's copy is in, and while the phone is installing.
#[derive(Debug, Default)]
pub struct Cancel(Mutex<State>);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Running,
    Held,
    Cancelled,
}

impl Cancel {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Stops the work; `false` when it is too late or it can't be stopped now.
    pub fn cancel(&self) -> bool {
        let mut state = self.state();
        if *state == State::Held {
            return false;
        }
        *state = State::Cancelled;
        true
    }

    pub fn is_cancelled(&self) -> bool {
        *self.state() == State::Cancelled
    }

    /// From here on it can't be stopped; an error when it has been already.
    pub(crate) fn hold(&self) -> Result<(), Problem> {
        let mut state = self.state();
        if *state == State::Cancelled {
            return Err(Problem::Cancelled);
        }
        *state = State::Held;
        Ok(())
    }

    pub(crate) fn release(&self) {
        let mut state = self.state();
        if *state == State::Held {
            *state = State::Running;
        }
    }
}

/// The phones of this computer.
pub trait Phones: Send + Sync {
    fn list(&self) -> Result<Vec<Found>, Problem>;
    /// Connects. The first time the phone asks its user whether to allow this computer, and this
    /// waits for the answer.
    fn open(&self, id: &PhoneId, cancel: &Cancel) -> Result<Box<dyn Phone>, Problem>;
}

/// One connected phone.
pub trait Phone {
    /// Runs a command: all of `input` goes to it, all it prints goes to `output`. An error means
    /// that the phone could not be asked, not that the command failed. Stops when cancelled.
    fn run(
        &mut self,
        command: &Command,
        input: &mut dyn Read,
        output: &mut dyn Write,
        cancel: &Cancel,
    ) -> io::Result<()>;
}
