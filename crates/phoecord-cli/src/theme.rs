//! `phoecord theme import <vencord-theme.css> [--out <file>] [--name <name>]` (task 2.3.2): a
//! Vencord CSS theme to a PhoeCord `theme.toml`. The work is in `phoecord_loader::theme::import`.
//!
//! `phoecord theme install <link> [--yes] [--apply]`: a theme from an `https` link, a `theme.toml`
//! or a CSS theme converted as `import` converts one, shown before it is installed. The work is in
//! `phoecord_loader::theme::{link, fetch}`.
//!
//! `phoecord theme quick-css on|off|path`: the user's own CSS over the theme
//! (`phoecord_loader::theme::quick`), off from here also when it hid the page that has its switch.
//!
//! `phoecord theme elements on|off|dump|reset|tree [--out <file>] [--under <id>]`: the element ID
//! recorder of the running client's loader (`phoecord_loader::element_ids`), through the control
//! file and the dump in PhoeCord's data folder. `tree` prints the dump as an indented tree with
//! each container's bounds, place and style.

use crate::tf;
use anyhow::{Context, Result};
use clap::Subcommand;
use phoecord_i18n::Localizer;
use phoecord_loader::element_ids::{self as rec, Control, Dump};
use phoecord_loader::theme::import::import;
use phoecord_loader::theme::{fetch, icon_packs, link, looks, quick, user_theme_path};
use phoecord_loader::ui::themes;
use phoecord_proxy::config::{Config, Paths};
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Subcommand)]
pub enum ThemeCmd {
    /// Turn a Vencord CSS theme into a theme.toml.
    Import {
        css: PathBuf,
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },
    /// Install a theme from an https link: a PhoeCord theme.toml or a Vencord CSS theme.
    Install {
        url: String,
        /// Install without asking.
        #[arg(long)]
        yes: bool,
        /// Make it the active theme too.
        #[arg(long)]
        apply: bool,
    },
    /// The user's own CSS over any theme: where it is, and whether it is used.
    QuickCss { action: QuickAction },
    /// Icon packs: the client's icons drawn from someone's SVG files.
    Icons {
        #[command(subcommand)]
        cmd: IconsCmd,
    },
    /// Record the element IDs Discord lays out (for porting CSS themes).
    Elements {
        action: ElementsAction,
        /// Copy the dump here too.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
        /// With `tree`: only what is under this ID.
        #[arg(long, value_name = "ID")]
        under: Option<String>,
    },
}

#[derive(clap::Subcommand)]
pub enum IconsCmd {
    /// The installed packs; `*` marks the one in use.
    List,
    /// Install a pack from an https link, a zip, a manifest.json or a folder.
    Install { from: String },
    /// Use this pack, or `none`.
    Use { id: String },
    /// Delete a pack.
    Remove { id: String },
}

/// What `phoecord theme quick-css` does.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum QuickAction {
    /// Use it.
    On,
    /// Keep the file, and do not use it.
    Off,
    /// Print where the file is.
    Path,
}

/// What `phoecord theme elements` asks of the loader.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ElementsAction {
    /// Start recording.
    On,
    /// Stop recording, keeping what was recorded.
    Off,
    /// Write and show what was recorded so far.
    Dump,
    /// Forget what was recorded.
    Reset,
    /// Write what was recorded and show it as a tree, with bounds and styles.
    Tree,
}

/// How long the loader is waited for: its watcher reads the control file twice a second or so.
const ANSWER: Duration = Duration::from_secs(8);
/// How many paths `dump` prints; the file has them all.
const SHOWN: usize = 40;

pub fn run(cmd: ThemeCmd, paths: &Paths, l10n: &Localizer) -> Result<()> {
    match cmd {
        ThemeCmd::Elements { action, out, under } => {
            elements(&paths.data, action, out, under.as_deref(), l10n)
        }
        ThemeCmd::Install { url, yes, apply } => install(paths, &url, yes, apply, l10n),
        ThemeCmd::Icons { cmd } => icons(paths, cmd, l10n),
        ThemeCmd::QuickCss { action } => {
            let on = match action {
                QuickAction::Path => {
                    println!("{}", quick::path(&paths.config).display());
                    return Ok(());
                }
                QuickAction::On => true,
                QuickAction::Off => false,
            };
            let mut config = config(paths)?;
            looks::apply(&mut config, &looks::Edit::QuickCss(on));
            config.save(&paths.config)?;
            println!(
                "{}",
                l10n.t(if on {
                    "cli-quick-css-on"
                } else {
                    "cli-quick-css-off"
                })
            );
            Ok(())
        }
        ThemeCmd::Import { css, out, name } => {
            let text = std::fs::read_to_string(&css).with_context(|| {
                tf(
                    l10n,
                    "cli-theme-err-read",
                    &[("path", &css.display().to_string())],
                )
            })?;
            let r = import(&text);
            let name = name.unwrap_or_else(|| {
                css.file_stem()
                    .map(|s| s.to_string_lossy().trim_end_matches(".theme").to_string())
                    .unwrap_or_else(|| "Imported".into())
            });
            for line in &r.bad {
                eprintln!("{}", tf(l10n, "cli-theme-bad", &[("what", line)]));
            }
            if !r.unsupported.is_empty() {
                eprintln!(
                    "{}",
                    tf(
                        l10n,
                        "cli-theme-unsupported",
                        &[("list", &r.unsupported.join(", "))]
                    )
                );
            }
            if r.colors.is_empty() {
                anyhow::bail!(l10n.t("cli-theme-none"));
            }
            let toml = r.to_toml(&name);
            match out {
                Some(path) => {
                    std::fs::write(&path, &toml).with_context(|| {
                        tf(
                            l10n,
                            "cli-theme-err-write",
                            &[("path", &path.display().to_string())],
                        )
                    })?;
                    println!(
                        "{}",
                        tf(
                            l10n,
                            "cli-theme-written",
                            &[
                                ("path", &path.display().to_string()),
                                ("count", &r.colors.len().to_string()),
                            ],
                        )
                    );
                }
                None => print!("{toml}"),
            }
            Ok(())
        }
    }
}

fn icons(paths: &Paths, cmd: IconsCmd, l10n: &Localizer) -> Result<()> {
    let say = |key: &str, args: &[(&str, &str)]| tf(l10n, key, args);
    let failed = |e: icon_packs::PackError| anyhow::anyhow!(e.text(&say));
    let dir = icon_packs::folder(&paths.data);
    let mut config = config(paths)?;
    let active = looks::Looks::read(&config).icon_pack;
    let mut switch = |to: Option<String>| -> Result<()> {
        looks::apply(&mut config, &looks::Edit::IconPack(to));
        config.save(&paths.config)
    };
    match cmd {
        IconsCmd::List => {
            for pack in icon_packs::list(&dir) {
                let mark = if active.as_ref() == Some(&pack.id) {
                    "*"
                } else {
                    " "
                };
                println!(
                    "{mark} {}\t{}\t{}\t{}",
                    pack.id, pack.name, pack.author, pack.icons
                );
            }
        }
        IconsCmd::Install { from } => {
            let is_link = from
                .get(..8)
                .is_some_and(|s| s.eq_ignore_ascii_case("https://"));
            let pack = match is_link {
                true => icon_packs::from_link(&from, &fetch::via(config.upstream.as_deref())),
                false => icon_packs::from_path(std::path::Path::new(&from)),
            };
            let pack = pack.map_err(failed)?;
            let id = icon_packs::install(&dir, &pack).map_err(failed)?;
            let count = pack.icons.len().to_string();
            println!(
                "{}",
                say("cli-icons-installed", &[("id", &id), ("count", &count)])
            );
            for (name, why) in &pack.refused {
                println!(
                    "{}",
                    say("cli-icons-refused", &[("name", name), ("why", why)])
                );
            }
        }
        IconsCmd::Use { id } if id == "none" => switch(None)?,
        IconsCmd::Use { id } => {
            icon_packs::load(&dir, &id).map_err(failed)?;
            switch(Some(id))?;
        }
        IconsCmd::Remove { id } => {
            icon_packs::remove(&dir, &id).map_err(failed)?;
            if active == Some(id) {
                switch(None)?;
            }
        }
    }
    Ok(())
}

fn config(paths: &Paths) -> Result<Config> {
    match paths.config.is_file() {
        true => Config::load(&paths.config),
        false => Ok(Config::default()),
    }
}

/// `phoecord theme install`: what the link holds, the question, then the theme in PhoeCord's
/// themes folder.
fn install(paths: &Paths, url: &str, yes: bool, apply: bool, l10n: &Localizer) -> Result<()> {
    let say = |key: &str, args: &[(&str, &str)]| tf(l10n, key, args);
    let failed = |e: link::LinkError| anyhow::anyhow!(e.text(&say));
    let config = config(paths)?;
    eprintln!("{}", l10n.t("cli-theme-link-reading"));
    let get = fetch::via(config.upstream.as_deref());
    let found = link::look(url, &get).map_err(failed)?;
    println!("{}", found.name);
    for line in found.lines(&say) {
        println!("  {line}");
    }
    if !yes {
        // As `phoecord install`: without a terminal a script must say yes on purpose.
        if !std::io::stdin().is_terminal() {
            anyhow::bail!(l10n.t("cli-theme-link-needs-yes"));
        }
        print!(
            "{} ",
            tf(l10n, "cli-theme-link-confirm", &[("name", &found.name)])
        );
        std::io::stdout().flush()?;
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        if !crate::catalog::is_yes(&line) {
            println!("{}", l10n.t("cli-theme-link-no"));
            return Ok(());
        }
    }
    let dir = paths.data.join("themes");
    let id = link::install(&dir, &found).map_err(failed)?;
    let path = dir.join(format!("{id}.toml")).display().to_string();
    let done = match apply {
        true => {
            themes::select(&dir, &id, &user_theme_path(&paths.config))?;
            "cli-theme-link-applied"
        }
        false => "cli-theme-link-done",
    };
    println!("{}", tf(l10n, done, &[("path", &path)]));
    Ok(())
}

/// `phoecord theme elements`: writes the control file, then waits for the loader's dump that
/// answers it.
fn elements(
    data: &Path,
    action: ElementsAction,
    out: Option<PathBuf>,
    under: Option<&str>,
    l10n: &Localizer,
) -> Result<()> {
    std::fs::create_dir_all(data).with_context(|| {
        tf(
            l10n,
            "cli-theme-err-write",
            &[("path", &data.display().to_string())],
        )
    })?;
    let mut control = rec::read_control(data);
    let control_path = rec::control_path(data);
    match action {
        ElementsAction::On => control.record = true,
        ElementsAction::Off => control.record = false,
        ElementsAction::Reset => control.reset = control.reset.wrapping_add(1),
        ElementsAction::Dump | ElementsAction::Tree => {}
    }
    control.dump = next_serial(control);
    rec::write_json(&control_path, &control).with_context(|| {
        tf(
            l10n,
            "cli-theme-err-write",
            &[("path", &control_path.display().to_string())],
        )
    })?;
    let dump_path = rec::dump_path(data);
    let Some(dump) = wait_for(&dump_path, control.dump) else {
        // The switch is kept in the control file for the next start; only a dump needs an answer.
        match action {
            ElementsAction::Dump | ElementsAction::Tree => {
                anyhow::bail!(l10n.t("cli-elements-no-answer"))
            }
            ElementsAction::On => eprintln!("{}", l10n.t("cli-elements-no-answer-on")),
            _ => eprintln!("{}", l10n.t("cli-elements-no-answer")),
        }
        return Ok(());
    };
    if let Some(why) = &dump.off {
        anyhow::bail!(tf(l10n, "cli-elements-off", &[("why", why)]));
    }
    match action {
        ElementsAction::On => println!("{}", l10n.t("cli-elements-on")),
        ElementsAction::Off => println!("{}", l10n.t("cli-elements-stopped")),
        ElementsAction::Reset => println!("{}", l10n.t("cli-elements-reset")),
        ElementsAction::Dump => print_dump(&dump, l10n),
        ElementsAction::Tree => print_tree(&dump, under, l10n),
    }
    let written = dump_path.display().to_string();
    println!(
        "{}",
        tf(
            l10n,
            "cli-elements-file",
            &[
                ("path", &written),
                ("count", &dump.elements.len().to_string())
            ]
        )
    );
    if let Some(out) = out {
        std::fs::copy(&dump_path, &out).with_context(|| {
            tf(
                l10n,
                "cli-theme-err-write",
                &[("path", &out.display().to_string())],
            )
        })?;
        println!(
            "{}",
            tf(
                l10n,
                "cli-theme-written-elements",
                &[("path", &out.display().to_string())]
            )
        );
    }
    Ok(())
}

/// A serial no dump on disk answers yet: one past the control file's, skipping zero.
fn next_serial(control: Control) -> u64 {
    control.dump.wrapping_add(1).max(1)
}

/// The dump that answers `serial`, once the loader writes it, or `None` after [`ANSWER`].
fn wait_for(path: &Path, serial: u64) -> Option<Dump> {
    let started = Instant::now();
    while started.elapsed() < ANSWER {
        let dump = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Dump>(&bytes).ok());
        if let Some(dump) = dump.filter(|d| d.serial == serial) {
            return Some(dump);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}

fn print_dump(dump: &Dump, l10n: &Localizer) {
    let state = if dump.recording {
        "cli-elements-recording"
    } else {
        "cli-elements-not-recording"
    };
    println!("{}", l10n.t(state));
    if dump.full {
        println!(
            "{}",
            tf(
                l10n,
                "cli-elements-full",
                &[("most", &rec::MOST_SEEN.to_string())]
            )
        );
    }
    for seen in dump.elements.iter().take(SHOWN) {
        println!("{:>8}  {}", seen.count, seen.path.join(" > "));
    }
    if dump.elements.len() > SHOWN {
        println!(
            "{}",
            tf(
                l10n,
                "cli-elements-more",
                &[("count", &(dump.elements.len() - SHOWN).to_string())]
            )
        );
    }
}

fn print_tree(dump: &Dump, under: Option<&str>, l10n: &Localizer) {
    if let Some(why) = &dump.bounds_off {
        println!("{}", tf(l10n, "cli-elements-no-bounds", &[("why", why)]));
    }
    let lines = rec::tree(&dump.elements, under);
    if lines.is_empty() {
        if let Some(id) = under {
            println!("{}", tf(l10n, "cli-elements-tree-none", &[("id", id)]));
        }
        return;
    }
    println!("{}", l10n.t("cli-elements-tree"));
    for line in lines {
        println!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dump_is_asked_for_by_a_new_nonzero_serial() {
        let control = Control::default();
        assert_eq!(next_serial(control), 1);
        let control = Control {
            dump: u64::MAX,
            ..Control::default()
        };
        assert_eq!(next_serial(control), 1);
    }

    #[test]
    fn only_the_dump_of_the_serial_asked_for_answers() {
        let dir = std::env::temp_dir().join(format!("phoecord-cli-eid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = rec::dump_path(&dir);
        let dump = Dump {
            serial: 3,
            ..Dump::default()
        };
        rec::write_json(&path, &dump).unwrap();
        assert_eq!(wait_for(&path, 3), Some(dump));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
