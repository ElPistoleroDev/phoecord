//! `phoecord-android-patcher --loader <libpcl.so> --out <folder> [--keystore <path>] <base.apk>
//! <split.apk>...`: the command line over the library of the same name.

mod cli;

use std::{env, fs, process};

use anyhow::Context;
use phoecord_android_patcher::{Job, Progress, default_keystore, patch};

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err:#}");
        process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let args = cli::Args::parse(env::args_os().skip(1))?;
    let keystore = match args.keystore {
        Some(path) => path,
        None => default_keystore().context("pass --keystore")?,
    };
    let loader =
        fs::read(&args.loader).with_context(|| format!("reading {}", args.loader.display()))?;
    let job = Job {
        apks: &args.apks,
        loader: &loader,
        keystore: &keystore,
        out: &args.out,
    };
    let patched = patch(&job, |step| match step {
        Progress::KeyMade(path) => println!(
            "made a new signing key at {}: keep it, updates need the same one (never share it)",
            path.display()
        ),
        Progress::Signed { name, done, total } => {
            println!("[{done}/{total}] aligned and signed {}", name.display());
        }
        _ => {}
    })?;

    println!("signed with {}", keystore.display());
    println!(
        "a Discord on the phone that was not signed with this key (the Play Store's, for one) has \
         to be uninstalled first; then install all of them at once:\n{}",
        cli::install_command(&patched.apks)
    );
    Ok(())
}
