//! Phones with 16 KB memory pages (Android 15 and later) load only libraries whose segments are
//! aligned to that. NDK r28 does it by default, r27 does not, so it is asked for here.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo::rustc-link-arg-cdylib=-Wl,-z,max-page-size=16384");
    }
}
