//! Flow (experimental, `docs/BYPASS.md`): putting the flow service with its driver on this PC and
//! taking it off again. The setup window and the CLI call these; both ask for administrator rights
//! once and wait for the answer.

/// The version of the installed flow service, `None` when it is not installed.
pub fn installed() -> Option<String> {
    None
}

/// The size of the package [`install`] downloads, in bytes; `None` when it is not known. The window
/// asks once, off its UI thread.
pub fn package_size() -> Option<u64> {
    None
}

/// The error of [`install`] when an antivirus took or locked one of Flow's files: its name, without
/// a path. The window finds it with `anyhow::Error::downcast_ref`.
#[derive(Debug)]
pub struct BlockedFile(pub String);

impl std::fmt::Display for BlockedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "an antivirus blocked {}", self.0)
    }
}

impl std::error::Error for BlockedFile {}

/// Fetches PhoeCord's own signed flow package, checks it and installs the service. `progress` gets
/// 0 to 100.
pub fn install(progress: &dyn Fn(u8)) -> anyhow::Result<()> {
    let _ = progress;
    anyhow::bail!("Flow is not part of this build")
}

/// Stops and removes the service, the driver and their folder. Nothing installed is not an error.
pub fn uninstall() -> anyhow::Result<()> {
    Ok(())
}
