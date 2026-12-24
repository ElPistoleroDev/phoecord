//! Phoenix's media engine, `discord_media_core.dll`, as this process has it loaded: waiting for it
//! and reading its sections. The client loads it later than the loader runs, when it starts its
//! voice engine; where the engine runs in a process of its own it never comes.

use phoecord_sigs::media_gain::{MODULE, Span};
use std::time::Duration;
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW, GetModuleHandleW,
};

/// How often to look whether the library is there.
const EVERY: Duration = Duration::from_secs(1);

/// The engine library's base, once it is loaded; it then stays loaded.
pub fn wait_for_engine() -> usize {
    let name: Vec<u16> = MODULE.encode_utf16().chain(Some(0)).collect();
    loop {
        // SAFETY: a NUL-terminated module name; only asks whether it is loaded.
        let seen = unsafe { GetModuleHandleW(name.as_ptr()) };
        std::thread::sleep(EVERY);
        if seen.is_null() {
            continue;
        }
        // A second later its loading is over.
        let mut module = std::ptr::null_mut();
        // SAFETY: as above, and a place for the handle; pinning keeps the module mapped for the
        // life of the process, which the detour needs.
        let pinned = unsafe {
            GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN, name.as_ptr(), &mut module)
        };
        if pinned != 0 && !module.is_null() {
            return module as usize;
        }
    }
}

/// What the locators read of the library.
pub struct Engine {
    /// The sections with code and with constants.
    pub spans: Vec<Span<'static>>,
    /// The exception directory.
    pub functions: &'static [u8],
}

/// Reads the headers of the library mapped at `base`.
///
/// # Safety
/// `base` must be a module mapped in this process that stays mapped.
pub unsafe fn read(base: usize) -> Result<Engine, String> {
    // SAFETY: the module's first page holds the headers, and `SizeOfImage` bytes from the base are
    // mapped. Only its sections are read, through the headers' own table.
    let image: &'static [u8] = unsafe {
        let len = crate::pe::Pe::image_size(std::slice::from_raw_parts(base as *const u8, 0x1000))
            .map_err(|e| e.to_string())?;
        std::slice::from_raw_parts(base as *const u8, len)
    };
    let pe = crate::pe::Pe::parse_mapped(image).map_err(|e| e.to_string())?;
    const EXECUTE: u32 = 0x2000_0000;
    const READ: u32 = 0x4000_0000;
    const WRITE: u32 = 0x8000_0000;
    let spans = pe
        .sections
        .iter()
        .filter(|s| s.characteristics & READ != 0)
        .filter(|s| s.characteristics & EXECUTE != 0 || s.characteristics & WRITE == 0)
        .filter_map(|s| {
            Some(Span {
                addr: base + s.virtual_address as usize,
                bytes: pe.section_data(s)?,
                executable: s.characteristics & EXECUTE != 0,
            })
        })
        .collect();
    let (rva, size) = pe.exception_dir;
    let functions = image
        .get(rva as usize..rva as usize + size as usize)
        .ok_or("no exception directory")?;
    Ok(Engine { spans, functions })
}
