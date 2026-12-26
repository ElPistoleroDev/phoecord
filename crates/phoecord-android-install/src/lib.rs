//! Phase 5, 5.4.4: PhoeCord put into the Discord on an Android phone, from the desktop and without
//! a command line. The installer window's Android page shows what is done here.
//!
//! [`Installer`] has the steps (`steps.rs` says in which order and why), over a [`Phone`] that is
//! asked fixed [`Command`]s. [`Adb`] finds the real phones: through the ADB server of this
//! computer when one runs, or else straight over USB, so that Google's tools are not needed.

mod adb;
mod answers;
mod command;
mod files;
mod kept;
mod phone;
mod problem;
mod steps;
#[cfg(test)]
mod tests;

pub use adb::Adb;
/// What the window gives [`Installer`] as Discord's certificate.
pub use phoecord_android_patcher::DISCORD_CERTIFICATE;
/// Where the signing key is kept, unless somebody asks for another place.
pub use phoecord_android_patcher::default_keystore;

pub use answers::{Refusal, Version};
pub use command::{ApkPath, Command, Session};
pub use phone::{Cancel, Found, Phone, PhoneId, Phones};
pub use problem::{BadFiles, Failure, Problem};
pub use steps::{Discord, Installer, Look, Outcome, Picked, Put, Ready, Run, Step};
