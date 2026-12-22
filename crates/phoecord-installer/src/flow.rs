//! Flow (experimental, `docs/BYPASS.md`): putting the flow service with its driver on this PC and
//! taking it off again. The setup window and the CLI call these; both ask for administrator rights
//! once and wait for the answer.

/// The version of the installed flow service, `None` when it is not installed.
pub fn installed() -> Option<String> {
    None
}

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
