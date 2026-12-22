//! `phoecord_installer::flow` from the command line, for the "Flow" workflow
//! (`scripts/package/flow-check.ps1`): `install`, `uninstall` or `status`.

use phoecord_installer::flow;

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("install") => flow::install(&|p| println!("{p} %"))?,
        Some("uninstall") => match flow::remove()? {
            Some(folder) => println!("removed {}", folder.display()),
            None => println!("nothing to remove"),
        },
        Some("status") => {}
        _ => anyhow::bail!("usage: flow install|uninstall|status"),
    }
    println!(
        "installed: {}, outdated: {}",
        flow::installed().as_deref().unwrap_or("no"),
        flow::outdated()
    );
    Ok(())
}
