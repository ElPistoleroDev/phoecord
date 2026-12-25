//! CollapsibleUI in the client: what [`crate::ui::collapsible_ui`] decides is put in effect here.
//!
//! - **Rules and state**: one thread ([`start`]) follows `config.toml` (a switch turned in
//!   PhoeCord's window, the CLI or by hand counts at once), the call, the theme and the presses,
//!   and gives the element rules engine the plugin's own rules over the theme's
//!   ([`element_rules::set_own`]). Never the UI thread: putting hooks in holds the others.
//! - **Widths** ([`prepare_configured`]): detours on the functions Discord sizes the two lists at
//!   the left with (`locate::channel::sidebar_widths`). Where they are not found or not taken,
//!   only those two lists cannot be hidden, and the log says so.
//! - **The menu** ([`MenuHook`]): on the root view, over everything, as the toasts are; under the
//!   title bar it would be painted over. Its button is drawn by [`crate::hooks::title_bar`].
//! - **Keys and the edge**: a `WH_GETMESSAGE` hook on the client's window thread, so they work in
//!   the client's own window only. Windows only: on Linux the button is there.
//!
//! **Not run on Phoenix yet.**

use crate::hooks::abi::Memory;
use crate::hooks::element::{Builders, Placement, holds_element};
use crate::hooks::element_rules::{self, refresh};
use crate::hooks::guard::LogFn;
use crate::hooks::kit_draw::KitDraw;
use crate::hooks::view_wrap::{RenderCall, ViewHook};
use crate::log::Logger;
use crate::theme::elements::Elements;
use crate::ui::collapsible_ui::{
    Ask, Effect, Hidden, Look, Now, Reveal, Settings, Texts, asked, button, menu,
};
use crate::ui::kit::Node;
use phoecord_plugins::collapsible_ui::{PLUGIN_ID, Part, in_call};
use phoecord_transport::config::{Config, Paths};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime};

/// The click keys of the menu's rows: a base of their own.
pub const MENU_KEYS: usize = crate::hooks::click::ROUTED_KEYS + (20 << 20);

/// The menu's element ID (element rules: `#phoecord-panels-menu`).
const MENU_ID: &str = "phoecord-panels-menu";

/// Under the title bar's row of buttons ([`crate::hooks::title_bar::PLACE`]).
const MENU_PLACE: Placement = Placement {
    top: 36.0,
    right: crate::hooks::title_bar::PLACE.right,
    from_bottom: false,
    from_left: true,
};

/// How often the config and the call are looked at.
const EVERY: Duration = Duration::from_millis(500);
/// How often the pointer is looked at while the lists are back.
const POINTER: Duration = Duration::from_millis(100);

/// What the UI thread reads.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown {
    settings: Settings,
    texts: Texts,
    /// The parts this client can hide, by their place in [`Part::ALL`].
    can: [bool; Part::ALL.len()],
}

impl Shown {
    fn can(&self, part: Part) -> bool {
        self.can[part as usize]
    }

    fn hidden(&self) -> Hidden {
        self.settings.hidden.only(|part| self.can(part))
    }

    /// Whether there is anything to show: the plugin is on and this client can hide something.
    fn usable(&self) -> bool {
        self.settings.on && self.can.contains(&true)
    }
}

static SHOWN: RwLock<Option<Shown>> = RwLock::new(None);
static MENU_OPEN: AtomicBool = AtomicBool::new(false);
/// Whether the lists are back for the pointer.
static REVEALED: AtomicBool = AtomicBool::new(false);
/// Where what the UI thread asks for goes.
static ASKS: Mutex<Option<Sender<Event>>> = Mutex::new(None);

/// Whether [`prepare_configured`]'s detours are in: only then can a list at the left be hidden.
static WIDTHS_IN: AtomicBool = AtomicBool::new(false);
/// Whether Discord is told that the server list is 0 wide.
static RAIL_GONE: AtomicBool = AtomicBool::new(false);
/// The channel column's width Discord is told (`f32` bits); NaN for its own.
static COLUMN: AtomicU32 = AtomicU32::new(f32::NAN.to_bits());
/// The user's own width of the sidebar, as Discord last had it (`f32` bits).
static OWN_WIDTH: AtomicU32 = AtomicU32::new(0);

/// What the thread is told.
#[derive(Clone, Copy, Debug)]
enum Event {
    Ask(Ask),
    /// The pointer came to the edge of the window `hwnd`, at Discord's zoom `zoom`.
    #[cfg_attr(not(windows), allow(dead_code))]
    Edge {
        hwnd: usize,
        zoom: f32,
    },
}

fn shown() -> Option<Shown> {
    SHOWN.read().unwrap_or_else(PoisonError::into_inner).clone()
}

fn send(event: Event) {
    let asks = ASKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(asks) = asks.as_ref() {
        let _ = asks.send(event);
    }
}

/// The button for the title bar's row, its click `key`; `None` while the plugin is off or this
/// client can hide nothing.
pub fn title_button(key: usize) -> Option<Node> {
    let shown = shown().filter(Shown::usable)?;
    let open = MENU_OPEN.load(Ordering::Acquire);
    Some(button(&shown.texts, shown.hidden(), open, key))
}

/// The button's click: opens or closes the menu.
pub fn toggle_menu() {
    MENU_OPEN.fetch_xor(true, Ordering::AcqRel);
    refresh::want_frame();
}

/// Starts the thread and routes the menu's clicks; `false` when either cannot be.
pub fn start() -> bool {
    let (asks, events) = channel();
    *ASKS.lock().unwrap_or_else(PoisonError::into_inner) = Some(asks);
    let routed = crate::hooks::click::route(MENU_KEYS, |key, _app| {
        if let Some(ask) = asked(key) {
            send(Event::Ask(ask));
        }
    });
    routed
        && std::thread::Builder::new()
            .name("phoecord-collapsible-ui".into())
            .spawn(move || Follower::new(Paths::resolve().config).run(&events))
            .is_ok()
}

fn stamp(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The thread's state.
struct Follower {
    config: std::path::PathBuf,
    seen: Option<SystemTime>,
    settings: Settings,
    texts: Texts,
    reveal: Reveal,
    /// The window whose edge the pointer came to, and Discord's zoom then.
    window: (usize, f32),
    theme: Option<Arc<Elements>>,
    look: Look,
    effect: Effect,
    log: Logger,
    said: Option<String>,
}

impl Follower {
    fn new(config: std::path::PathBuf) -> Follower {
        Follower {
            config,
            seen: None,
            settings: Settings::default(),
            texts: Texts::default(),
            reveal: Reveal::default(),
            window: (0, 1.0),
            theme: None,
            look: Look::default(),
            effect: Effect::default(),
            log: Logger::from_env(),
            said: None,
        }
    }

    fn run(mut self, events: &Receiver<Event>) {
        loop {
            self.read_config();
            self.put();
            let wait = if self.reveal.on { POINTER } else { EVERY };
            match events.recv_timeout(wait) {
                Ok(Event::Ask(ask)) => self.ask(ask),
                Ok(Event::Edge { hwnd, zoom }) => {
                    if self.settings.on && self.settings.show_on_hover {
                        self.window = (hwnd, zoom);
                        self.reveal.start();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if self.reveal.on {
                let stay = self.pointer_stays();
                self.reveal.look(stay, Instant::now());
            }
        }
    }

    fn read_config(&mut self) {
        let now = stamp(&self.config);
        if now == self.seen {
            return;
        }
        // Half-written or broken: the last good one stays, and the next look tries again.
        let Ok(config) = Config::load(&self.config) else {
            return;
        };
        self.seen = now;
        let settings = Settings::of(&config);
        if settings.bad_keys != self.settings.bad_keys && !settings.bad_keys.is_empty() {
            self.log.log(&format!(
                "{PLUGIN_ID}: not a key: {}",
                settings.bad_keys.join(", ")
            ));
        }
        self.settings = settings;
        let tr = phoecord_i18n::Localizer::new(&crate::ui::settings::language(&config));
        self.texts = Texts::of(|key| tr.t(key));
    }

    /// Hides or shows what `ask` says, at once and in `config.toml`.
    fn ask(&mut self, ask: Ask) {
        if !self.settings.on {
            return;
        }
        let before = self.settings.hidden;
        let after = ask.after(before);
        self.settings.hidden = after;
        self.reveal = Reveal::default();
        let edit = |config: &mut Config| {
            for part in Part::ALL {
                if before.has(part) != after.has(part) {
                    config
                        .set_plugin_setting(PLUGIN_ID, part.setting(), after.has(part).into())
                        .map_err(|e| format!("{e:#}"))?;
                }
            }
            Ok(())
        };
        if let Err(e) = write(&self.config, edit) {
            self.log.log(&format!(
                "{PLUGIN_ID}: hidden until the restart only, config.toml was not written ({e})"
            ));
        }
    }

    /// Whether the pointer is on the lists that came back, or holds something.
    fn pointer_stays(&self) -> bool {
        let (hwnd, zoom) = self.window;
        let width = f32::from_bits(OWN_WIDTH.load(Ordering::Relaxed));
        let end =
            crate::ui::collapsible_ui::lists_end(self.settings.hidden, self.settings.row, width)
                + self.look.rail_margin;
        pointer::stays(hwnd, zoom, end)
    }

    /// Puts what is so now in effect, when it changed.
    fn put(&mut self) {
        let rules = element_rules::unusable();
        if let Some(why) = rules.as_ref().filter(|_| self.settings.on)
            && self.said.as_ref() != Some(why)
        {
            self.log.log(&format!(
                "{PLUGIN_ID}: nothing can be hidden, element rules: {why}"
            ));
            self.said = Some(why.clone());
        }
        let widths = WIDTHS_IN.load(Ordering::Acquire);
        let can = Part::ALL.map(|part| {
            rules.is_none()
                && match part {
                    // A row's room is that plugin's: hiding the list would leave it empty.
                    Part::Servers => widths && !self.settings.row,
                    Part::Channels => widths,
                    _ => true,
                }
        });
        let shown = Shown {
            settings: self.settings.clone(),
            texts: self.texts.clone(),
            can,
        };
        let hidden = if shown.usable() {
            shown.hidden()
        } else {
            Hidden::default()
        };
        let theme = element_rules::theme_rules();
        let same = match (&theme, &self.theme) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.look = Look::of(theme.as_deref());
            self.theme = theme;
        }
        if !hidden.lists() {
            self.reveal = Reveal::default();
        }
        REVEALED.store(self.reveal.on, Ordering::Release);
        let effect = Effect::of(
            Now {
                hidden,
                revealed: self.reveal.on,
                in_call: in_call(),
                row: self.settings.row,
            },
            self.look,
        );
        let new = {
            let mut kept = SHOWN.write().unwrap_or_else(PoisonError::into_inner);
            let new = kept.as_ref() != Some(&shown);
            if new {
                *kept = Some(shown);
            }
            new
        };
        if effect != self.effect {
            self.effect = effect;
            RAIL_GONE.store(self.effect.rail, Ordering::Release);
            let column = self.effect.column.unwrap_or(f32::NAN);
            COLUMN.store(column.to_bits(), Ordering::Release);
            OVER.store(self.effect.over, Ordering::Release);
            let own =
                self.effect.css.as_ref().map(|css| {
                    Arc::new(Elements::parse(std::slice::from_ref(css), &BTreeMap::new()))
                });
            element_rules::set_own(own, &self.log);
            refresh::want_frame();
        } else if new {
            refresh::want_frame();
        }
    }
}

/// [`Effect::over`].
static OVER: AtomicBool = AtomicBool::new(false);
/// The id of the window's body, under its title bar. Its first child holds the two lists and the
/// user panel, the page comes after it.
const BODY: &[u8] = b"app-body";

/// Before a container's layout: the window's body, when what is in it is to be painted in another
/// order. For [`raise`] once it is laid out.
///
/// # Safety
/// `call` is Discord's, of the container layout, before the original runs.
#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub(crate) unsafe fn body(call: &crate::hooks::element_ids::Call) -> Option<usize> {
    if !OVER.load(Ordering::Acquire) {
        return None;
    }
    let found = element_rules::FOUND.get()?;
    let [window, _, env, ..] = call.x;
    if env == 0 {
        return None;
    }
    // SAFETY: the closure's first word is the `Div` being laid out.
    let div = unsafe { *(env as *const usize) };
    if div == 0 {
        return None;
    }
    // SAFETY: the window Discord is laying out in, the container's own id pushed last.
    let stack = unsafe { found.stack(window) }?;
    let last = stack.len().checked_sub(1)?;
    (stack.name(last) == Some(BODY)).then_some(div)
}

/// Has the first child of the body at `div` painted, and so clicked, over the others. Its place
/// is laid out already and stays.
///
/// # Safety
/// `div` is the live `Div` [`body`] gave, just laid out and not painted yet.
#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub(crate) unsafe fn raise(div: usize) {
    // SAFETY: the caller's `Div`, which only its own frame touches.
    if let Some(children) = unsafe { element_rules::layout::children(div as *mut u8) }
        && children.len() > 1
    {
        children.rotate_left(1);
    }
}

/// Changes `config.toml` with `edit`: through the engine when it runs in this process, which then
/// follows it, else in the file, which the proxy follows.
fn write(path: &Path, edit: impl FnOnce(&mut Config) -> Result<(), String>) -> Result<(), String> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    if let Some(running) = crate::start::running() {
        let engine = running.engine();
        let config = engine.shared.persist(edit)?;
        engine.apply(config);
        return Ok(());
    }
    crate::ui::settings::persist_file(path, edit).map(drop)
}

/// The menu, on the root view's render.
pub struct MenuHook<M> {
    memory: M,
    builders: Builders,
    log: LogFn,
    off: AtomicBool,
}

impl<M: Memory + Send + Sync + 'static> MenuHook<M> {
    /// # Safety
    /// `builders`, with their text, styling, layout and clicks, must be the client's own
    /// functions, and the surface registered only on the root view's render in that client.
    pub unsafe fn new(memory: M, builders: Builders, log: LogFn) -> MenuHook<M> {
        MenuHook {
            memory,
            builders,
            log,
            off: AtomicBool::new(false),
        }
    }

    fn turn_off(&self, why: &str) {
        if !self.off.swap(true, Ordering::AcqRel) {
            (self.log)(&format!("{PLUGIN_ID}: no menu ({why}); the keys work"));
        }
    }
}

impl<M: Memory + Send + Sync + 'static> ViewHook for MenuHook<M> {
    fn after(&self, call: &RenderCall) {
        messages::install_once(&self.log);
        if !MENU_OPEN.load(Ordering::Acquire) || self.off.load(Ordering::Acquire) {
            return;
        }
        let Some(shown) = shown().filter(Shown::usable) else {
            return;
        };
        let at = call.out + crate::hooks::overlay::APP_CONTENT;
        // Checked before anything is built: an element made for nothing would never be dropped.
        if !holds_element(&self.memory, at) {
            return self.turn_off("the root view's output is not an element");
        }
        let kit = KitDraw {
            builders: &self.builders,
            key_base: MENU_KEYS,
            secondary: None,
        };
        let node = menu(&shown.texts, shown.hidden(), |part| shown.can(part));
        // SAFETY: `new`'s contract: the functions are the client's own, and this runs from the
        // wrap of the root view's render, right after it, on the UI thread. The card is used
        // once, right here.
        let drawn = unsafe {
            match kit.draw(&node) {
                Some(card) => self.builders.overlay_column_named(
                    &self.memory,
                    at,
                    &[card],
                    MENU_PLACE,
                    MENU_ID,
                ),
                // No room for a new text: nothing in this draw, not off for good.
                None => Ok(crate::hooks::element::strings_full()),
            }
        };
        match drawn {
            Ok(true) => {}
            Ok(false) => self.turn_off("it cannot be pinned in this client"),
            Err(e) => self.turn_off(&format!("nothing added: {e:?}")),
        }
    }
}

#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub use widths::prepare_configured;

/// The detours on Discord's own widths.
#[cfg(all(native_hooks, target_arch = "x86_64"))]
mod widths {
    use super::{COLUMN, OWN_WIDTH, PLUGIN_ID, RAIL_GONE, WIDTHS_IN};
    use crate::hook::{HookError, HookSet};
    use crate::log::Logger;
    use crate::ui::collapsible_ui::{Settings, sidebar_width};
    use phoecord_sigs::locate::channel::SidebarWidths;
    use phoecord_transport::config::Config;
    use std::cell::Cell;
    use std::sync::OnceLock;
    use std::sync::atomic::Ordering;

    /// `f32 width(&RootModel, &App)`.
    type WidthFn = unsafe extern "C-unwind" fn(usize, usize) -> f32;
    /// `save(&RootModel, &mut Context)`.
    type SaveFn = unsafe extern "C-unwind" fn(usize, usize);
    /// `f32 rail()`.
    type RailFn = unsafe extern "C-unwind" fn() -> f32;

    /// Discord's own functions.
    struct Originals {
        width: WidthFn,
        save: SaveFn,
        /// `None` with the list in a row, whose width is that plugin's to answer: 0 for what
        /// lies beside the list.
        rail: Option<RailFn>,
    }

    static ORIGINALS: OnceLock<Originals> = OnceLock::new();

    thread_local! {
        /// Whether Discord is saving the width to its settings on this thread.
        static SAVING: Cell<bool> = const { Cell::new(false) };
    }

    /// Prepares the detours in `set` when `config` switches the plugin on; logs why not. Returns
    /// what to log once the set is installed.
    ///
    /// # Safety
    /// `base` must be the load address of the image the structural locators ran on.
    pub unsafe fn prepare_configured(
        log: &Logger,
        set: &mut HookSet,
        base: usize,
        config: &Config,
    ) -> Option<String> {
        if !config.is_enabled(PLUGIN_ID) || crate::hooks::skip::skipped(PLUGIN_ID) {
            return None;
        }
        let found = match crate::structural::current().map(|s| &s.targets.sidebar_widths) {
            Some(Ok(found)) => Ok(*found),
            Some(Err(e)) => Err(e.clone()),
            None => Err("no structural locators on this build".to_owned()),
        };
        let before = set.len();
        let row = Settings::of(config).row;
        // SAFETY: the unique matches of their locators in this image, with the shapes read there.
        let put =
            found.and_then(|at| unsafe { put(set, base, at, row) }.map_err(|e| e.to_string()));
        match put {
            Ok(originals) => {
                let _ = ORIGINALS.set(originals);
                Some(format!(
                    "{PLUGIN_ID}: the server and channel lists' widths are hooked"
                ))
            }
            Err(e) => {
                let _ = set.roll_back(before);
                log.log(&format!(
                    "{PLUGIN_ID}: the server and channel lists cannot be hidden ({e})"
                ));
                None
            }
        }
    }

    /// Says that the detours [`prepare_configured`] prepared are installed.
    pub fn installed() {
        WIDTHS_IN.store(ORIGINALS.get().is_some(), Ordering::Release);
    }

    /// # Safety
    /// As [`prepare_configured`], with `at` found in that image.
    unsafe fn put(
        set: &mut HookSet,
        base: usize,
        at: SidebarWidths,
        row: bool,
    ) -> Result<Originals, HookError> {
        // SAFETY: forwarded; the detours have the functions' own shapes.
        unsafe {
            let width = set
                .add(
                    (base + at.width) as *const (),
                    width as WidthFn as *const (),
                )?
                .original();
            let save = set
                .add((base + at.save) as *const (), save as SaveFn as *const ())?
                .original();
            let rail = if row {
                None
            } else {
                let rail = set
                    .add((base + at.rail) as *const (), rail as RailFn as *const ())?
                    .original();
                Some(std::mem::transmute::<*const (), RailFn>(rail))
            };
            Ok(Originals {
                width: std::mem::transmute::<*const (), WidthFn>(width),
                save: std::mem::transmute::<*const (), SaveFn>(save),
                rail,
            })
        }
    }

    unsafe extern "C-unwind" fn width(root: usize, app: usize) -> f32 {
        let Some(originals) = ORIGINALS.get() else {
            // Discord's own least width: not reached, the detour is in only after the originals.
            return 264.0;
        };
        // SAFETY: Discord's own call, handed on.
        let own = unsafe { (originals.width)(root, app) };
        if SAVING.get() {
            return own;
        }
        OWN_WIDTH.store(own.to_bits(), Ordering::Relaxed);
        let column = f32::from_bits(COLUMN.load(Ordering::Acquire));
        // SAFETY: takes nothing and reads Discord's own constants.
        let rail = originals.rail.map_or(0.0, |rail| unsafe { rail() });
        sidebar_width(
            own,
            rail,
            RAIL_GONE.load(Ordering::Acquire),
            (!column.is_nan()).then_some(column),
        )
    }

    unsafe extern "C-unwind" fn save(root: usize, cx: usize) {
        /// Puts the flag back when Discord's function unwinds, too.
        struct Saving;
        impl Drop for Saving {
            fn drop(&mut self) {
                SAVING.set(false);
            }
        }
        let Some(originals) = ORIGINALS.get() else {
            return;
        };
        SAVING.set(true);
        let _saving = Saving;
        // SAFETY: Discord's own call, handed on.
        unsafe { (originals.save)(root, cx) };
    }

    unsafe extern "C-unwind" fn rail() -> f32 {
        if RAIL_GONE.load(Ordering::Acquire) {
            return 0.0;
        }
        match ORIGINALS.get().and_then(|originals| originals.rail) {
            // SAFETY: Discord's own call, handed on.
            Some(rail) => unsafe { rail() },
            None => crate::ui::collapsible_ui::RAIL,
        }
    }
}

#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub use widths::installed as widths_installed;

/// Where the pointer is, for the thread.
mod pointer {
    #[cfg(not(windows))]
    pub fn stays(_: usize, _: f32, _: f32) -> bool {
        false
    }

    /// Whether the pointer is inside `hwnd` left of `end` (at 100% zoom), or a mouse button is
    /// held: something is dragged, or a click is on its way.
    #[cfg(windows)]
    pub fn stays(hwnd: usize, zoom: f32, end: f32) -> bool {
        use windows_sys::Win32::Foundation::{POINT, RECT};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos};
        let mut at = POINT { x: 0, y: 0 };
        let mut size = RECT::default();
        // SAFETY: plain queries into locals; a window that is gone fails them.
        unsafe {
            if [VK_LBUTTON, VK_RBUTTON]
                .iter()
                .any(|b| GetAsyncKeyState(i32::from(*b)) < 0)
            {
                return true;
            }
            if GetCursorPos(&mut at) == 0 || GetClientRect(hwnd as _, &mut size) == 0 {
                return false;
            }
        }
        let Some((x, y)) = in_window(hwnd, at, zoom) else {
            return false;
        };
        // The strip left of the client area resizes the window; past it the pointer has left.
        let inside = y >= 0.0 && x > -EDGE_OUT;
        inside && crate::ui::collapsible_ui::on_lists(end, x)
    }

    /// How far left of the window the pointer still counts as at its edge.
    #[cfg(windows)]
    const EDGE_OUT: f32 = 10.0;

    /// The screen point `at` in `hwnd`, in Discord's pixels at 100% zoom.
    #[cfg(windows)]
    pub fn in_window(
        hwnd: usize,
        mut at: windows_sys::Win32::Foundation::POINT,
        zoom: f32,
    ) -> Option<(f32, f32)> {
        use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
        use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
        // SAFETY: plain queries of a window into a local; one that is gone fails them.
        let dpi = unsafe {
            if ScreenToClient(hwnd as _, &mut at) == 0 {
                return None;
            }
            GetDpiForWindow(hwnd as _)
        };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 } * zoom.max(0.1);
        Some((at.x as f32 / scale, at.y as f32 / scale))
    }
}

/// The client's window messages: the keys, and the pointer at the edge.
mod messages {
    use crate::hooks::guard::LogFn;

    /// Puts the hook on the calling thread, once per process; says in the log when it cannot.
    pub fn install_once(log: &LogFn) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            if !install() {
                log(&format!(
                    "{}: no keys and no showing at the edge here; the title bar's button works",
                    super::PLUGIN_ID
                ));
            }
        });
    }

    #[cfg(not(windows))]
    fn install() -> bool {
        false
    }

    #[cfg(windows)]
    fn install() -> bool {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_GETMESSAGE};
        // SAFETY: a thread hook (no module handle) on this thread with a procedure of this
        // module, which stays loaded for the life of the process.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_GETMESSAGE,
                Some(on_message),
                std::ptr::null_mut(),
                GetCurrentThreadId(),
            )
        };
        !hook.is_null()
    }

    #[cfg(windows)]
    unsafe extern "system" fn on_message(
        code: i32,
        wparam: windows_sys::Win32::Foundation::WPARAM,
        lparam: windows_sys::Win32::Foundation::LPARAM,
    ) -> windows_sys::Win32::Foundation::LRESULT {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, HC_ACTION, MSG, PM_REMOVE, WM_KEYDOWN, WM_MOUSEMOVE, WM_NCMOUSEMOVE,
            WM_NULL, WM_SYSKEYDOWN,
        };
        if code == HC_ACTION as i32 && wparam == PM_REMOVE as usize && lparam != 0 {
            // SAFETY: for `WH_GETMESSAGE`, `lparam` is the `MSG` the thread is taking from its
            // queue, which the hook may change before it is dispatched.
            let msg = unsafe { &mut *(lparam as *mut MSG) };
            // Nothing may unwind into Windows.
            let taken =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match msg.message {
                    WM_KEYDOWN | WM_SYSKEYDOWN => key(msg.wParam, msg.lParam),
                    WM_MOUSEMOVE if msg.wParam & BUTTONS == 0 => {
                        moved(msg.hwnd as usize, msg.pt);
                        false
                    }
                    WM_NCMOUSEMOVE => {
                        moved(msg.hwnd as usize, msg.pt);
                        false
                    }
                    _ => false,
                }))
                .unwrap_or(false);
            if taken {
                msg.message = WM_NULL;
            }
        }
        // SAFETY: hands the message on to the next hook, as every hook procedure must.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    /// `MK_LBUTTON | MK_RBUTTON | MK_MBUTTON`: with one held something is dragged.
    #[cfg(windows)]
    const BUTTONS: usize = 0x0001 | 0x0002 | 0x0010;

    /// Whether the key press is one of the plugin's, which then does not reach Discord.
    #[cfg(windows)]
    fn key(vk: usize, lparam: isize) -> bool {
        use crate::hooks::hotkeys::Hotkey;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN, VK_SHIFT,
        };
        let held = |vk: u16| {
            // SAFETY: a plain query of this thread's key state.
            unsafe { GetKeyState(i32::from(vk)) < 0 }
        };
        let ctrl = held(VK_CONTROL);
        // AltGr comes as Ctrl with the right Alt: it types.
        if ctrl && held(VK_RMENU) {
            return false;
        }
        let mods = [
            (held(VK_MENU), 1),
            (ctrl, 2),
            (held(VK_SHIFT), 4),
            (held(VK_LWIN) || held(VK_RWIN), 8),
        ];
        let pressed = Hotkey {
            mods: mods.iter().filter(|(on, _)| *on).map(|(_, m)| m).sum(),
            vk: vk as u32,
        };
        let ask = {
            let shown = super::SHOWN
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            shown
                .as_ref()
                .filter(|shown| shown.usable())
                .and_then(|shown| shown.settings.key(pressed))
        };
        let Some(ask) = ask else { return false };
        // Bit 30: the key was down already, a repeat.
        if lparam & (1 << 30) == 0 {
            super::send(super::Event::Ask(ask));
        }
        true
    }

    /// The pointer moved to `at` on the screen, over `hwnd`.
    #[cfg(windows)]
    fn moved(hwnd: usize, at: windows_sys::Win32::Foundation::POINT) {
        use std::sync::atomic::Ordering;
        if super::REVEALED.load(Ordering::Acquire) {
            return;
        }
        let (hidden, row) = {
            let shown = super::SHOWN
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(shown) = shown
                .as_ref()
                .filter(|s| s.usable() && s.settings.show_on_hover)
            else {
                return;
            };
            (shown.hidden(), shown.settings.row)
        };
        if !hidden.lists() {
            return;
        }
        let zoom = super::element_rules::zoom();
        if let Some((x, y)) = super::pointer::in_window(hwnd, at, zoom)
            && crate::ui::collapsible_ui::at_edge(hidden, row, x, y)
        {
            super::send(super::Event::Edge { hwnd, zoom });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown_with(can: [bool; Part::ALL.len()]) -> Shown {
        let mut settings = Settings {
            on: true,
            ..Settings::default()
        };
        settings.hidden.set(Part::Channels, true);
        settings.hidden.set(Part::Members, true);
        Shown {
            settings,
            texts: Texts::default(),
            can,
        }
    }

    #[test]
    fn a_part_this_client_cannot_hide_is_not_hidden() {
        let all = shown_with([true; Part::ALL.len()]);
        assert!(all.usable() && all.hidden().has(Part::Channels));
        let mut can = [true; Part::ALL.len()];
        can[Part::Channels as usize] = false;
        let few = shown_with(can);
        assert!(few.usable() && !few.hidden().lists() && few.hidden().has(Part::Members));
        assert!(!shown_with([false; Part::ALL.len()]).usable());
        let mut off = shown_with([true; Part::ALL.len()]);
        off.settings.on = false;
        assert!(!off.usable(), "the plugin was switched off");
    }

    #[test]
    fn a_press_is_written_to_the_config_and_nothing_else_changes() {
        let dir = std::env::temp_dir().join(format!("phoecord-panels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            "[plugins.collapsible_ui]\nenabled = true\nmembers = true\n",
        )
        .unwrap();
        let mut follower = Follower::new(path.clone());
        follower.read_config();
        follower.ask(Ask::Turn(Part::Servers));
        let read = Settings::of(&Config::load(&path).unwrap());
        assert!(read.on && read.hidden.has(Part::Servers) && read.hidden.has(Part::Members));
        assert_eq!(read.hidden, follower.settings.hidden);
        follower.ask(Ask::All);
        assert!(!Settings::of(&Config::load(&path).unwrap()).hidden.any());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
