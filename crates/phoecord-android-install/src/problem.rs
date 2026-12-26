//! What can go wrong, as the window has to tell it apart. The words are the window's.

use std::io;
use std::path::PathBuf;

use crate::answers::Refusal;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The user has not allowed this computer on the phone.
    NotAuthorized,
    /// Another program on this computer uses the phone.
    Busy,
    /// The system does not let us at the phone's USB: no driver (Windows), no rights (Linux).
    NoAccess(String),
    /// The phone was unplugged or stopped answering.
    Gone(String),
    /// Android before 9; its version.
    TooOld(String),
    NotArm64,
    NoDiscord,
    /// Discord came with the phone: it can't be removed, so ours can't take its place.
    SystemDiscord,
    /// Discord has PhoeCord already, and there is no copy of the original on this computer.
    NoOriginal {
        version: String,
        folder: PathBuf,
    },
    /// The Discord on the phone is no longer the one the APKs were made for.
    Changed,
    /// Bytes needed, and free ones if the phone told them.
    PhoneSpace {
        need: u64,
        free: Option<u64>,
    },
    ComputerSpace,
    /// `libpcl.so` is not where it should be.
    NoLoader(PathBuf),
    /// The patcher did not take these APKs or could not write its own.
    Patcher(String),
    /// The phone refused to install.
    Refused(Refusal),
    /// The phone refused to uninstall; nothing has changed on it.
    NotRemoved(Refusal),
    /// The phone's answer is not one we know.
    Answer(String),
    /// A file on this computer could not be read or written.
    File(String),
    Cancelled,
}

impl Problem {
    pub(crate) fn file(error: &io::Error) -> Self {
        if error.kind() == io::ErrorKind::StorageFull {
            Self::ComputerSpace
        } else {
            Self::File(error.to_string())
        }
    }
}

/// A failure of the steps that may leave the phone without Discord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub problem: Problem,
    /// Discord is, or may be, gone from the phone. [`crate::Installer::recover`] goes on from here.
    pub removed: bool,
}

impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
        Self {
            problem,
            removed: false,
        }
    }
}
