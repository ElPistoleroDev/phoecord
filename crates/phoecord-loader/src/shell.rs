//! Handing a link to Windows (the browser, or an app's scheme): what the profile's buttons and the
//! plugins' menu entries open, in the client (an in-process launch) and in `phoecord.exe` (the
//! proxy transport, through the `player` feature).

use crate::ui::clipboard::{copy_text, paste_text};

/// Sets what plugins' menu entries do outside the client: open links and apps, copy texts, save
/// files and play videos. Called by whichever process runs the plugins: the DLL on an in-process
/// launch, `phoecord launch` on the proxy transport.
pub fn register_outside() {
    // ViewIcons' menu entries open their picture in the browser, as the profile's buttons do.
    phoecord_plugins::view_icons::set_opener(open_url);
    // The 2.4.14 entries: links open in the browser, texts go to the clipboard.
    phoecord_plugins::outside::set_opener(open_url);
    phoecord_plugins::outside::set_copier(copy_text);
    // P.42: QuickMention's mention goes into the message box, when the client is in front.
    phoecord_plugins::outside::set_paster(paste_text);
    // P.49: DirectFileDownload saves attachments to the Downloads folder.
    phoecord_plugins::outside::set_downloader(crate::download::start);
    // 2.3.18: PictureInPicture plays a video in a window of PhoeCord's own.
    phoecord_plugins::outside::set_player(crate::video_window::open);
    // ExportMessages writes its files to the Downloads folder and shows them there.
    phoecord_plugins::outside::set_exporter(crate::export_file::start);
    phoecord_plugins::outside::set_revealer(reveal);
    std::thread::spawn(|| {
        crate::export_file::clean(&crate::export_file::folder(), std::time::SystemTime::now())
    });
    // PdfPreview shows a PDF in a window of PhoeCord's own (WebView2's viewer: Windows only).
    #[cfg(all(windows, target_arch = "x86_64"))]
    phoecord_plugins::outside::set_pdf_viewer(crate::pdf_window::open);
    // P.26: AddAttachments asks for a file in the system's open dialog.
    #[cfg(all(
        feature = "dll",
        any(windows, target_os = "linux", target_os = "macos")
    ))]
    phoecord_plugins::outside::set_picker(pick_file);
}

/// Shows the open dialog on a thread of its own (it waits for the user) and hands `done` the
/// file, read whole when it is at most `max` bytes.
#[cfg(all(
    feature = "dll",
    any(windows, target_os = "linux", target_os = "macos")
))]
fn pick_file(title: &str, max: u64, done: phoecord_plugins::outside::Picked) -> bool {
    use phoecord_plugins::outside::Pick;
    let title = title.to_string();
    std::thread::Builder::new()
        .name("phoecord-pick-file".into())
        .spawn(move || {
            let pick = match crate::ui::file_dialog::open(&title, ("All files", "*.*")) {
                None => Pick::Cancelled,
                Some(path) => read_picked(&path, max),
            };
            done(pick);
        })
        .is_ok()
}

/// The file at `path` as [`pick_file`] hands it: refused unread past `max` bytes.
pub fn read_picked(path: &std::path::Path, max: u64) -> phoecord_plugins::outside::Pick {
    use phoecord_plugins::outside::Pick;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    match std::fs::metadata(path) {
        Ok(meta) if meta.len() > max => Pick::TooLarge { name },
        Ok(_) => match std::fs::read(path) {
            // It may have grown since.
            Ok(data) if data.len() as u64 > max => Pick::TooLarge { name },
            Ok(data) => Pick::File { name, data },
            Err(_) => Pick::Unreadable { name },
        },
        Err(_) => Pick::Unreadable { name },
    }
}

/// Shows the file at `path` in the system's file manager, selected where that is possible; on a
/// thread of its own. `false` when there is no such file.
pub fn reveal(path: &str) -> bool {
    let path = std::path::PathBuf::from(path);
    path.is_file()
        && std::thread::Builder::new()
            .name("phoecord-reveal".into())
            .spawn(move || show_in_folder(&path))
            .is_ok()
}

#[cfg(windows)]
fn show_in_folder(path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: this thread is new and becomes an apartment, as the shell wants; the path ends with
    // a 0 and the item list is freed once used.
    unsafe {
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let item = ILCreateFromPathW(wide.as_ptr());
        if !item.is_null() {
            SHOpenFolderAndSelectItems(item, 0, std::ptr::null(), 0);
            ILFree(item);
        }
        if com {
            CoUninitialize();
        }
    }
}

#[cfg(not(windows))]
fn show_in_folder(path: &std::path::Path) {
    let mut command = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(path);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path.parent().unwrap_or(path));
        c
    };
    let _ = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Whether `url` has no spaces or control characters.
fn plain(url: &str) -> bool {
    !url.chars().any(|c| c.is_control() || c == ' ')
}

/// Whether [`open_url`] opens `url`: an `https` link without spaces or control characters.
pub fn may_open(url: &str) -> bool {
    url.starts_with("https://") && plain(url)
}

/// Opens `url` in the default browser: what [`may_open`] lets through only (a picture of
/// Discord's CDN, as ViewIcons gives them, a page). `false` when refused.
pub fn open_url(url: &str) -> bool {
    may_open(url) && shell_open(url)
}

/// Hands `url` to the shell; `false` when it failed.
fn shell_open(url: &str) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (verb, target) = (wide("open"), wide(url));
        // SAFETY: both strings are NUL-terminated and live through the call; no window owns it.
        let done = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        done as usize > 32
    }
    // Linux (3.4.4): the desktop's opener, `xdg-open`, which hands the link to the default
    // browser or app and returns at once.
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .envs(crate::ui::clipboard::desktop_env())
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
    }
    // macOS (P.89): `open` hands the link to the default browser or app and returns at once.
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = url;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_plugins::outside::Pick;

    #[test]
    fn a_picked_file_is_read_whole_unless_too_large() {
        let dir = std::env::temp_dir().join(format!("phoecord-pick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("note.txt");
        std::fs::write(&path, b"hello").unwrap();
        assert_eq!(
            read_picked(&path, 5),
            Pick::File {
                name: "note.txt".into(),
                data: b"hello".to_vec()
            }
        );
        assert_eq!(
            read_picked(&path, 4),
            Pick::TooLarge {
                name: "note.txt".into()
            }
        );
        assert_eq!(
            read_picked(&dir.join("gone.txt"), 5),
            Pick::Unreadable {
                name: "gone.txt".into()
            }
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
