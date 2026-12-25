//! Draws the icons of an icon pack ([`crate::theme::icon_packs`]) in place of the client's own.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! Every bundled icon is asked for by its path, `icons/<Name>.svg`, with `Svg::path`, and read from
//! the client's asset bundle when it is first painted; GPUI then keeps the picture by its path. So
//! two detours (`phoecord_sigs::locate::svg::bundled_icons`):
//!
//! - `Svg::path` gives an icon the pack has a path of PhoeCord's own, which names the icon's
//!   content: another pack is another path, and no picture kept from before is shown for it;
//! - the asset loader answers such a path with the pack's bytes, in memory of the client's own
//!   allocator, which the client frees.
//!
//! The hooks go in with the first pack, so a run without one changes nothing. Without a pack they
//! pass every call on. x86-64 only: elsewhere the page says the packs are not drawn.

// Without hooks (macOS) only the notes to the page and the log are used.
#![cfg_attr(not(native_hooks), allow(dead_code))]

use crate::log::Logger;
use crate::theme::icon_packs::{Pack, key};
use crate::ui::themes::digest;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// In front of the paths [`Icons::path`] gives out.
const PREFIX: &str = "phoecord/icon-pack/";
/// The most different icons one run gives paths to; these and their bytes stay until it ends,
/// since the client may ask for one of them at any later paint.
const MAX_HANDED: usize = 8192;
/// The longest path looked at.
const MAX_PATH: usize = 256;

/// An icon of the pack in use: its path, and its bytes.
type Icon = (String, Arc<[u8]>);

/// The pack in use, and what was given out in this run.
#[derive(Default)]
struct Icons {
    /// By icon key.
    pack: HashMap<String, Icon>,
    /// By the path that was given out.
    handed: HashMap<&'static str, Arc<[u8]>>,
}

impl Icons {
    fn set(&mut self, pack: Option<&Pack>) {
        self.pack = pack
            .into_iter()
            .flat_map(|pack| &pack.icons)
            .map(|(key, svg)| {
                let path = format!("{PREFIX}{}.svg", &digest(svg)[..32]);
                (key.clone(), (path, Arc::from(svg.as_slice())))
            })
            .collect();
    }

    /// The pack's path for the client's `path`, when it is an icon the pack has.
    fn path(&mut self, path: &str) -> Option<&'static str> {
        let name = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
        let (path, svg) = self.pack.get(&key(name))?;
        if let Some((known, _)) = self.handed.get_key_value(path.as_str()) {
            return Some(known);
        }
        if self.handed.len() >= MAX_HANDED {
            return None;
        }
        let path: &'static str = Box::leak(path.clone().into_boxed_str());
        self.handed.insert(path, svg.clone());
        Some(path)
    }
}

static ICONS: Mutex<Option<Icons>> = Mutex::new(None);
/// Counts [`show`], for each thread's [`SEEN`].
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Whether a pack is in use.
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn with<T>(work: impl FnOnce(&mut Icons) -> T) -> T {
    let mut icons = ICONS.lock().unwrap_or_else(PoisonError::into_inner);
    work(icons.get_or_insert_default())
}

/// Puts `pack` in use, or none, and has the window drawn again.
pub fn show(pack: Option<&Pack>, log: &Logger) {
    with(|icons| icons.set(pack));
    ACTIVE.store(pack.is_some(), Ordering::Release);
    GENERATION.fetch_add(1, Ordering::AcqRel);
    #[cfg(native_hooks)]
    {
        if pack.is_some() {
            install::sync(log);
        }
        super::element_rules::refresh::want();
    }
    #[cfg(not(native_hooks))]
    if pack.is_some() {
        log.log("icon pack: not drawn (no hooks for this system)");
    }
}

#[cfg(native_hooks)]
pub use install::start;

/// Notes where the client's image is; nothing to do without hooks.
#[cfg(not(native_hooks))]
pub fn start(_: &Logger, _: usize) {}

/// Why the client cannot draw a pack in this run, when it cannot.
pub fn off_reason() -> Option<String> {
    #[cfg(native_hooks)]
    return install::off_reason();
    #[cfg(not(native_hooks))]
    Some("no hooks for this system".to_owned())
}

#[cfg(native_hooks)]
mod install {
    use super::{ACTIVE, GENERATION, MAX_PATH, PREFIX, with};
    use crate::hook::{HookError, HookSet};
    use crate::log::Logger;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};

    /// `Option<Vec<u8>>` as the asset loader returns it; [`super::Icons`] only makes `Some`.
    #[repr(C)]
    pub(super) struct Loaded {
        pub cap: usize,
        pub ptr: *mut u8,
        pub len: usize,
    }

    /// `(out, path, len) -> out`.
    type LoadFn = unsafe extern "C-unwind" fn(*mut Loaded, *const u8, usize) -> *mut Loaded;
    /// `(out, svg, path, len) -> out`.
    type PathFn = unsafe extern "C-unwind" fn(*mut u8, *mut u8, *const u8, usize) -> *mut u8;
    type AllocFn = unsafe extern "C-unwind" fn(usize, usize) -> *mut u8;

    /// Addresses in this process.
    #[derive(Clone, Copy)]
    struct Site {
        load: usize,
        path: usize,
        alloc: usize,
    }

    enum State {
        /// [`start`] did not run yet.
        Waiting,
        Off(String),
        Ready(Site),
        Installed,
    }

    static STATE: Mutex<State> = Mutex::new(State::Waiting);
    static LOAD: OnceLock<LoadFn> = OnceLock::new();
    static PATH: OnceLock<PathFn> = OnceLock::new();
    static ALLOC: OnceLock<AllocFn> = OnceLock::new();

    thread_local! {
        /// What each path the client asked for became, by the address and length of its text: the
        /// client's are `'static`. For one [`GENERATION`].
        #[allow(clippy::type_complexity)]
        static SEEN: RefCell<(u64, HashMap<(usize, usize), Option<&'static str>>)> =
            RefCell::default();
    }

    pub fn off_reason() -> Option<String> {
        match &*STATE.lock().unwrap_or_else(PoisonError::into_inner) {
            State::Off(why) => Some(why.clone()),
            _ => None,
        }
    }

    /// Takes what the locators found, `base` being the client's image, and puts the hooks in when a
    /// pack waits for them.
    pub fn start(log: &Logger, base: usize) {
        let found = crate::structural::current()
            .ok_or_else(|| "no structural locators on this build".to_owned())
            .and_then(|s| {
                let icons = s.targets.bundled_icons.as_ref().map_err(Clone::clone)?;
                let allocator = s.targets.allocator.as_ref().map_err(Clone::clone)?;
                Ok(Site {
                    load: base + icons.load,
                    path: base + icons.path,
                    alloc: base + allocator.alloc,
                })
            });
        *STATE.lock().unwrap_or_else(PoisonError::into_inner) = match found {
            Ok(site) => State::Ready(site),
            Err(why) => {
                log.log(&format!("icon pack: off on this build ({why})"));
                State::Off(why)
            }
        };
        if ACTIVE.load(Ordering::Acquire) {
            sync(log);
        }
    }

    /// Puts the hooks in, once.
    pub(super) fn sync(log: &Logger) {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let State::Ready(site) = *state else {
            return;
        };
        let installed = match crate::hook::global().lock() {
            Ok(mut set) => set.install_new(|set| prepare(set, site)),
            Err(_) => {
                log.log("icon pack: off (hook set poisoned)");
                *state = State::Off("hook set poisoned".to_owned());
                return;
            }
        };
        *state = match installed {
            Ok(()) => {
                log.log("icon pack: the client's icons are answered from the pack");
                super::super::element_rules::refresh::want();
                State::Installed
            }
            Err(why) => {
                log.log(&format!("icon pack: off ({why})"));
                State::Off(why.to_string())
            }
        };
    }

    fn prepare(set: &mut HookSet, site: Site) -> Result<(), HookError> {
        // SAFETY: the client's `__rust_alloc`, as the structural locator found it.
        let _ = ALLOC.set(unsafe { std::mem::transmute::<usize, AllocFn>(site.alloc) });
        // SAFETY: each target is the entry of the one function the structural locator found, checked
        // to be hookable, and each detour has its signature.
        let (load, path) = unsafe {
            (
                set.add(site.load as *const (), load_detour as LoadFn as *const ())?,
                set.add(site.path as *const (), path_detour as PathFn as *const ())?,
            )
        };
        // SAFETY: the relocated originals of those functions.
        unsafe {
            let _ = LOAD.set(std::mem::transmute::<*const (), LoadFn>(load.original()));
            let _ = PATH.set(std::mem::transmute::<*const (), PathFn>(path.original()));
        }
        Ok(())
    }

    /// The text the client passed.
    ///
    /// # Safety
    /// `path` is a `&str`'s pointer and `len` its length.
    unsafe fn text<'a>(path: *const u8, len: usize) -> Option<&'a str> {
        if path.is_null() || !(1..=MAX_PATH).contains(&len) {
            return None;
        }
        // SAFETY: the caller's contract.
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(path, len) }).ok()
    }

    /// The pack's path for the client's, if any. Asked for each icon of every draw.
    ///
    /// # Safety
    /// As [`text`]; the text is `'static`.
    unsafe fn swapped(path: *const u8, len: usize) -> Option<&'static str> {
        if !ACTIVE.load(Ordering::Acquire) {
            return None;
        }
        let now = GENERATION.load(Ordering::Acquire);
        SEEN.try_with(|seen| {
            let mut seen = seen.try_borrow_mut().ok()?;
            if seen.0 != now {
                *seen = (now, HashMap::new());
            }
            *seen.1.entry((path as usize, len)).or_insert_with(|| {
                // SAFETY: the caller's contract.
                let text = unsafe { text(path, len) }?;
                with(|icons| icons.path(text))
            })
        })
        .ok()
        .flatten()
    }

    /// # Safety
    /// The client's own call of `Svg::path`.
    unsafe extern "C-unwind" fn path_detour(
        out: *mut u8,
        svg: *mut u8,
        path: *const u8,
        len: usize,
    ) -> *mut u8 {
        // SAFETY: `Svg::path` takes a `&'static str`.
        let ours = catch_unwind(|| unsafe { swapped(path, len) })
            .ok()
            .flatten();
        let (path, len) = ours.map_or((path, len), |p| (p.as_ptr(), p.len()));
        match PATH.get() {
            // SAFETY: the original, with the client's arguments and a `'static` path.
            Some(original) => unsafe { original(out, svg, path, len) },
            // Set before the hook goes in.
            None => out,
        }
    }

    /// The bytes of a path of PhoeCord's own, in the client's memory.
    fn serve(path: &str, alloc: AllocFn) -> Option<Loaded> {
        path.strip_prefix(PREFIX)?;
        let svg: Arc<[u8]> = with(|icons| icons.handed.get(path).cloned())?;
        // SAFETY: the client's allocator; the size is not zero (`svg_check` refuses an empty one).
        let ptr = unsafe { alloc(svg.len(), 1) };
        if ptr.is_null() {
            return None;
        }
        // SAFETY: `ptr` holds `svg.len()` fresh bytes.
        unsafe { std::ptr::copy_nonoverlapping(svg.as_ptr(), ptr, svg.len()) };
        Some(Loaded {
            cap: svg.len(),
            ptr,
            len: svg.len(),
        })
    }

    /// # Safety
    /// The client's own call of its asset loader.
    unsafe extern "C-unwind" fn load_detour(
        out: *mut Loaded,
        path: *const u8,
        len: usize,
    ) -> *mut Loaded {
        let ours = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the loader takes a `&str`.
            serve(unsafe { text(path, len) }?, *ALLOC.get()?)
        }));
        if let Ok(Some(loaded)) = ours {
            // SAFETY: `out` is the loader's return slot, three words.
            unsafe { out.write(loaded) };
            return out;
        }
        match LOAD.get() {
            // SAFETY: the original, with the client's arguments.
            Some(original) => unsafe { original(out, path, len) },
            // Set before the hook goes in.
            None => out,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        unsafe extern "C-unwind" fn alloc(size: usize, align: usize) -> *mut u8 {
            assert_eq!(align, 1);
            Box::leak(vec![0u8; size].into_boxed_slice()).as_mut_ptr()
        }

        #[test]
        fn a_path_given_out_is_served_after_the_pack_went() {
            let pack = super::super::tests::pack(&[("settings", "<svg/>")]);
            with(|icons| icons.set(Some(&pack)));
            ACTIVE.store(true, Ordering::Release);
            GENERATION.fetch_add(1, Ordering::AcqRel);
            let ask = "icons/Settings.svg";
            // SAFETY: a `'static` text.
            let ours = unsafe { swapped(ask.as_ptr(), ask.len()) }.unwrap();
            with(|icons| icons.set(None));
            ACTIVE.store(false, Ordering::Release);
            // SAFETY: as above.
            assert_eq!(unsafe { swapped(ask.as_ptr(), ask.len()) }, None);
            let served = serve(ours, alloc).unwrap();
            // SAFETY: what `serve` wrote.
            let bytes = unsafe { std::slice::from_raw_parts(served.ptr, served.len) };
            assert_eq!((bytes, served.cap), (&b"<svg/>"[..], 6));
            assert!(serve(ask, alloc).is_none());
            assert!(serve("phoecord/icon-pack/none.svg", alloc).is_none());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn pack(icons: &[(&str, &str)]) -> Pack {
        Pack {
            icons: icons
                .iter()
                .map(|(key, svg)| ((*key).to_owned(), svg.as_bytes().to_vec()))
                .collect(),
            ..Pack::default()
        }
    }

    #[test]
    fn an_icon_of_the_pack_gets_a_path_of_its_content() {
        let mut icons = Icons::default();
        assert_eq!(icons.path("icons/Settings.svg"), None);
        icons.set(Some(&pack(&[("settings", "<svg/>"), ("mic", "<svg />")])));
        let first = icons.path("icons/Settings.svg").unwrap();
        assert!(first.starts_with(PREFIX));
        assert_eq!(icons.path("icons/Settings.svg"), Some(first));
        assert_ne!(icons.path("icons/Mic.svg"), Some(first));
        for other in ["icons/Other.svg", "features_ui/settings.svg", "Settings"] {
            assert_eq!(icons.path(other), None, "{other}");
        }
        // Another pack, then the first again: its pictures the client kept still fit.
        icons.set(Some(&pack(&[("settings", "<svg  />")])));
        assert_ne!(icons.path("icons/Settings.svg"), Some(first));
        icons.set(Some(&pack(&[("settings", "<svg/>")])));
        assert_eq!(icons.path("icons/Settings.svg"), Some(first));
        assert_eq!(icons.handed.len(), 3);
        icons.set(None);
        assert_eq!(icons.path("icons/Settings.svg"), None);
    }
}
