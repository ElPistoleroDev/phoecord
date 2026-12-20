// SPDX-License-Identifier: GPL-3.0-or-later
// Behaviour from Vencord's AccountPanelServerProfile,
// Copyright (c) 2024 Vendicated and contributors.

//! AccountPanelServerProfile (P.69): a right press on the account panel's avatar and name opens
//! your own profile popout for the server that is open (the account profile on Home), and with
//! "prioritize server profile" a left press does too.
//!
//! **The press.** An empty `div` of PhoeCord's is pinned over the avatar and name, with one
//! mouse-down listener of its own. It does not block the pointer, so hover and clicks reach the
//! panel under it; only the press it takes is stopped from going further.
//!
//! **The popout** is the client's own opener (`phoecord_sigs::locate::profile_popout`): the
//! window, the app and a block with the server, the user, the point and a weak handle of the
//! `Workspace`. The handle is found by the `Workspace`'s `TypeId` in the state of the views
//! rendering around it: GPUI's `Entity` and `WeakEntity` are the entity's id, the pointer to the
//! app's reference counts and the `TypeId`, so a weak handle is a copy of those with the weak
//! count raised.

use crate::found::View;
use crate::hooks::abi::Memory;
use crate::hooks::element::{Accessor, Block, Builders, Placement, holds_element};
use crate::hooks::guard::LogFn;
use crate::hooks::style::{Length, Style};
use crate::hooks::view_wrap::{RenderCall, ViewHook};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The overlay's element ID (element rules: `#phoecord-account-profile`).
const ID: &str = "phoecord-account-profile";

/// The avatar and name at the left of the account panel: its buttons start past this width.
const WIDTH: f32 = 180.0;
const HEIGHT: f32 = 50.0;
/// From the window's left and bottom edges: the panel's inset and a margin inside it.
const INSET: f32 = 12.0;

/// GPUI's `DispatchPhase::Bubble`.
const BUBBLE: u8 = 0;
/// In a `MouseDownEvent`: the position, two `f32`s.
const EVENT_POSITION: usize = 0x08;
/// In a `MouseDownEvent`: the button.
const EVENT_BUTTON: usize = 0x10;
const LEFT: u8 = 2;
const RIGHT: u8 = 3;

/// One listener: the box's data pointer, then its vtable.
const LISTENER: usize = 16;
/// An empty `Vec`: no capacity, a dangling pointer of the element's alignment, no length.
const EMPTY: [usize; 3] = [0, 8, 0];

/// How much of a view's state is searched for the handle, and of each box it points to.
const STATE_BYTES: usize = 0x2000;
const BOXED_BYTES: usize = 0x100;
/// The handle is looked for again every this many renders of a view.
const LOOK_EVERY: usize = 64;

/// `fn(&mut Window, &mut App, *const Args)`.
pub type Open = unsafe extern "C-unwind" fn(usize, usize, *const [u64; 8]);
/// `Hitbox::is_hovered(&Hitbox, &Window) -> bool`.
pub type Hovered = unsafe extern "C-unwind" fn(usize, usize) -> bool;

/// What the surface needs of the client.
#[derive(Clone, Copy)]
pub struct Client {
    pub open: Open,
    pub hovered: Hovered,
    /// A `Div`'s interactivity.
    pub interactivity: Accessor,
    /// The client's `__rust_alloc`.
    pub alloc: unsafe extern "C-unwind" fn(usize, usize) -> usize,
    /// `Interactivity` offset of the mouse-down listeners.
    pub listeners: usize,
    /// `App` offset of `propagate_event`.
    pub propagate_event: usize,
    /// The `Workspace`'s `TypeId`.
    pub workspace_type: [u8; 16],
}

/// What the surface asks PhoeCord.
pub struct Ask {
    pub enabled: Box<dyn Fn() -> bool + Send + Sync>,
    pub left_too: Box<dyn Fn() -> bool + Send + Sync>,
    pub own_user: Box<dyn Fn() -> Option<u64> + Send + Sync>,
    pub open_server: Box<dyn Fn() -> Option<u64> + Send + Sync>,
}

/// A handle of the `Workspace`: its entity id and the app's reference counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle {
    pub entity: u64,
    pub counts: usize,
}

struct Shared {
    client: Client,
    ask: Ask,
    handle: Mutex<Option<Handle>>,
    log: LogFn,
}

/// The listener carries no data, so what it needs is here: one surface per process.
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// Whether `address` could be a heap pointer.
fn pointer(address: usize) -> bool {
    address >= 0x10000 && address.is_multiple_of(8) && address < 1 << 47
}

/// The handle stored at `at`, if the words there are one of an entity of `kind`.
fn handle_at(mem: &dyn Memory, at: usize, kind: &[u8; 16]) -> Option<Handle> {
    let entity = mem.word(at)? as u64;
    let counts = mem.word(at.checked_add(8)?)?;
    let mut found = [0; 16];
    let same = mem.read(at.checked_add(16)?, &mut found) && found == *kind;
    // A live entity's id has a version; the counts are an `Arc`'s two, both at least one.
    let live = same
        && entity >> 32 != 0
        && pointer(counts)
        && mem.word(counts).is_some_and(|strong| strong > 0)
        && mem.word(counts + 8).is_some_and(|weak| weak > 0);
    live.then_some(Handle { entity, counts })
}

/// The words of the `len` bytes at `base`, up to the first that cannot be read.
fn words(mem: &dyn Memory, base: usize, len: usize) -> Vec<usize> {
    let mut found = Vec::new();
    let mut chunk = [0u8; 64];
    for at in (0..len).step_by(chunk.len()) {
        if !mem.read(base.wrapping_add(at), &mut chunk) {
            break;
        }
        found.extend(
            chunk
                .as_chunks::<8>()
                .0
                .iter()
                .map(|&word| u64::from_le_bytes(word) as usize),
        );
    }
    found
}

/// Looks for a handle of an entity of `kind` in the view state at `state`, then in what the
/// state points to.
pub fn find_handle(mem: &dyn Memory, state: usize, kind: &[u8; 16]) -> Option<Handle> {
    let low = u64::from_le_bytes(kind[..8].try_into().ok()?) as usize;
    let search = |base: usize, words: &[usize]| {
        words
            .iter()
            .enumerate()
            .skip(2)
            .filter(|&(_, &word)| word == low)
            .find_map(|(i, _)| handle_at(mem, base + (i - 2) * 8, kind))
    };
    let own = words(mem, state, STATE_BYTES);
    search(state, &own).or_else(|| {
        own.iter()
            .filter(|&&word| pointer(word))
            .find_map(|&at| search(at, &words(mem, at, BOXED_BYTES)))
    })
}

/// Whether a press is one to open the popout for.
fn takes(button: u8, phase: u8, left_too: bool) -> bool {
    phase == BUBBLE && (button == RIGHT || (left_too && button == LEFT))
}

/// The opener's argument block: the server, the user, the point, then the weak handle.
fn arguments(
    server: Option<u64>,
    user: u64,
    (x, y): (f32, f32),
    handle: Handle,
    kind: &[u8; 16],
) -> [u64; 8] {
    let half = |at: usize| {
        let mut bytes = [0; 8];
        bytes.copy_from_slice(&kind[at..at + 8]);
        u64::from_le_bytes(bytes)
    };
    [
        u64::from(server.is_some()),
        server.unwrap_or(0),
        user,
        u64::from(x.to_bits()) | u64::from(y.to_bits()) << 32,
        handle.entity,
        handle.counts as u64,
        half(0),
        half(8),
    ]
}

/// # Safety
/// The client calls this through [`VTABLE`] only, with its own arguments to a mouse-down
/// listener, on its UI thread.
unsafe extern "C-unwind" fn on_press(
    _data: usize,
    event: usize,
    phase: u8,
    hitbox: usize,
    window: usize,
    app: usize,
) {
    // Nothing may unwind into the client's event dispatch.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(shared) = SHARED.get() {
            // SAFETY: forwarded from the client's call.
            unsafe { press(shared, event, phase, hitbox, window, app) };
        }
    }));
}

/// # Safety
/// As [`on_press`].
unsafe fn press(
    shared: &Shared,
    event: usize,
    phase: u8,
    hitbox: usize,
    window: usize,
    app: usize,
) {
    if !pointer(event) || !(shared.ask.enabled)() {
        return;
    }
    // SAFETY: `event` is the client's `&MouseDownEvent`.
    let (button, position) = unsafe {
        let base = event as *const u8;
        (
            base.add(EVENT_BUTTON).read(),
            base.add(EVENT_POSITION)
                .cast::<(f32, f32)>()
                .read_unaligned(),
        )
    };
    let left_too = button == LEFT && (shared.ask.left_too)();
    if !takes(button, phase, left_too) {
        return;
    }
    // SAFETY: the client's own function, on the listener's own hitbox and window.
    if !unsafe { (shared.client.hovered)(hitbox, window) } {
        return;
    }
    let server = (shared.ask.open_server)();
    // A left press keeps the client's own popout where there is no server to show.
    if button == LEFT && server.is_none() {
        return;
    }
    let (Some(user), Some(handle)) = (
        (shared.ask.own_user)(),
        *shared.handle.lock().unwrap_or_else(PoisonError::into_inner),
    ) else {
        (shared.log)("account panel profile: the user or the workspace is not known yet");
        return;
    };
    let args = arguments(
        server,
        user,
        position,
        handle,
        &shared.client.workspace_type,
    );
    // SAFETY: `handle.counts` is the live `Arc` of the app's entity counts, which the app holds
    // as long as it runs; the weak count raised here is the handle's, which the opener takes
    // and the client drops. `propagate_event` is a `bool` of `App`. The opener gets the
    // listener's own window and app and a block of its layout.
    unsafe {
        AtomicUsize::from_ptr((handle.counts + 8) as *mut usize).fetch_add(1, Ordering::Relaxed);
        ((app + shared.client.propagate_event) as *mut u8).write(0);
        (shared.client.open)(window, app, &args);
    }
}

type Listener = unsafe extern "C-unwind" fn(usize, usize, u8, usize, usize, usize);

/// A Rust `dyn Fn` vtable of a closure with nothing in it: the client frees nothing.
#[repr(C)]
struct VTable {
    drop_in_place: usize,
    size: usize,
    align: usize,
    call_once: Listener,
    call_mut: Listener,
    call: Listener,
}

static VTABLE: VTable = VTable {
    drop_in_place: 0,
    size: 0,
    align: 1,
    call_once: on_press,
    call_mut: on_press,
    call: on_press,
};

/// Gives the `Div` at `div` the press listener; `false`, leaving it as it was, when it has one
/// already or the client has no memory.
///
/// # Safety
/// `client`'s functions must be the client's own and `div` a `Div` `div()` has just made.
unsafe fn listen(client: &Client, div: usize) -> bool {
    // SAFETY: the caller's contract. The list is inside the interactivity; an empty one owns
    // nothing, and the buffer is the client's allocation of one listener, which it frees.
    unsafe {
        let list = ((client.interactivity)(div) + client.listeners) as *mut [usize; 3];
        if list.read() != EMPTY {
            return false;
        }
        let buffer = (client.alloc)(LISTENER, 8) as *mut [usize; 2];
        if buffer.is_null() {
            return false;
        }
        buffer.write([1, (&raw const VTABLE) as usize]);
        list.write([1, buffer as usize, 1]);
    }
    true
}

/// The hook of one view: every view looks for the workspace, the account panel also gets the
/// overlay.
pub struct Hook<M> {
    memory: M,
    builders: Builders,
    view: View,
    shared: Arc<Shared>,
    renders: AtomicU64,
    off: AtomicBool,
}

/// The surface's two hooks, on `DiscordApp` and on `PanelView`.
///
/// # Safety
/// `client` and `builders` must be the client's own, and the hooks registered only on the views
/// they are made for, in that client.
pub unsafe fn hooks<M: Memory + Clone + Send + Sync + 'static>(
    memory: M,
    builders: Builders,
    client: Client,
    ask: Ask,
    log: LogFn,
) -> Option<[(View, Hook<M>); 2]> {
    let shared = Arc::new(Shared {
        client,
        ask,
        handle: Mutex::new(None),
        log,
    });
    SHARED.set(shared.clone()).ok()?;
    Some([View::App, View::AccountPanel].map(|view| {
        let hook = Hook {
            memory: memory.clone(),
            builders,
            view,
            shared: shared.clone(),
            renders: AtomicU64::new(0),
            off: AtomicBool::new(false),
        };
        (view, hook)
    }))
}

impl<M: Memory + Send + Sync + 'static> Hook<M> {
    fn look(&self, state: usize) {
        let render = self.renders.fetch_add(1, Ordering::Relaxed);
        if !render.is_multiple_of(LOOK_EVERY as u64) {
            return;
        }
        let Some(found) = find_handle(&self.memory, state, &self.shared.client.workspace_type)
        else {
            return;
        };
        let mut handle = self
            .shared
            .handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if handle.replace(found).is_none() {
            (self.shared.log)("account panel profile: the workspace is found");
        }
    }

    fn pin(&self, out: usize) {
        if !holds_element(&self.memory, out) {
            return;
        }
        let style = Style {
            width: Some(Length::Px(WIDTH)),
            height: Some(Length::Px(HEIGHT)),
            ..Style::default()
        };
        let block = Block {
            style,
            ..Block::default()
        };
        let mut listening = false;
        // SAFETY: `hooks`' contract: this runs right after `PanelView`'s render on the UI
        // thread; the listener is written into the `div` just made, and the element is appended
        // once.
        let pinned = unsafe {
            let client = &self.shared.client;
            match self
                .builders
                .block_with(&block, |div| listening = listen(client, div))
            {
                Ok(built) if built.styled && listening => self.builders.overlay_named(
                    &self.memory,
                    out,
                    &[built.element],
                    Placement {
                        top: INSET,
                        right: INSET,
                        from_bottom: true,
                        from_left: true,
                    },
                    ID,
                ),
                Ok(_) => Ok(false),
                Err(e) => Err(e),
            }
        };
        if !matches!(pinned, Ok(true)) && !self.off.swap(true, Ordering::AcqRel) {
            (self.shared.log)("account panel profile: off (the press area cannot be pinned)");
        }
    }
}

impl<M: Memory + Send + Sync + 'static> ViewHook for Hook<M> {
    fn after(&self, call: &RenderCall) {
        if self.off.load(Ordering::Acquire) || !(self.shared.ask.enabled)() {
            return;
        }
        self.look(call.state);
        if self.view == View::AccountPanel {
            self.pin(call.out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIND: [u8; 16] = *b"workspace-typeid";

    /// Reads the test's own memory, inside the given ranges only.
    struct Ranges(Vec<(usize, usize)>);

    impl Memory for Ranges {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            let inside = self
                .0
                .iter()
                .any(|&(start, len)| addr >= start && addr + buf.len() <= start + len);
            if inside {
                // SAFETY: inside a live buffer of the test's.
                unsafe {
                    std::ptr::copy_nonoverlapping(addr as *const u8, buf.as_mut_ptr(), buf.len());
                }
            }
            inside
        }
    }

    fn range(words: &[usize]) -> (usize, usize) {
        (words.as_ptr() as usize, size_of_val(words))
    }

    fn stored(counts: &[usize]) -> [usize; 4] {
        let half = |at: usize| usize::from_le_bytes(KIND[at..at + 8].try_into().unwrap());
        [1 << 32 | 7, counts.as_ptr() as usize, half(0), half(8)]
    }

    #[test]
    fn the_handle_is_found_in_the_state_or_in_a_box_it_points_to() {
        let counts = vec![1usize, 2];
        let mut inline = vec![0usize; 64];
        inline[9..13].copy_from_slice(&stored(&counts));
        let mem = Ranges(vec![range(&inline), range(&counts)]);
        let expected = Some(Handle {
            entity: 1 << 32 | 7,
            counts: counts.as_ptr() as usize,
        });
        assert_eq!(find_handle(&mem, range(&inline).0, &KIND), expected);

        let mut boxed = vec![0usize; 16];
        boxed[2..6].copy_from_slice(&stored(&counts));
        let mut state = vec![0usize; 8];
        state[3] = boxed.as_ptr() as usize;
        let mem = Ranges(vec![range(&state), range(&boxed), range(&counts)]);
        assert_eq!(find_handle(&mem, range(&state).0, &KIND), expected);
    }

    #[test]
    fn a_dead_or_foreign_entity_is_no_handle() {
        let counts = vec![1usize, 0];
        let mut state = vec![0usize; 16];
        state[..4].copy_from_slice(&stored(&counts));
        let mem = Ranges(vec![range(&state), range(&counts)]);
        assert_eq!(find_handle(&mem, range(&state).0, &KIND), None);
        assert_eq!(
            find_handle(&mem, range(&state).0, b"another-type-id!"),
            None
        );
    }

    #[test]
    fn right_presses_open_and_left_ones_only_when_asked() {
        assert!(takes(RIGHT, BUBBLE, false));
        assert!(!takes(LEFT, BUBBLE, false));
        assert!(takes(LEFT, BUBBLE, true));
        assert!(!takes(RIGHT, 1, false));
        assert!(!takes(4, BUBBLE, true));
    }

    #[test]
    fn the_arguments_are_the_server_the_user_the_point_and_the_handle() {
        let handle = Handle {
            entity: 9,
            counts: 0x1000,
        };
        let args = arguments(Some(5), 6, (1.0, 2.0), handle, &KIND);
        assert_eq!(args[..3], [1, 5, 6]);
        assert_eq!(
            args[3],
            u64::from(1.0f32.to_bits()) | u64::from(2.0f32.to_bits()) << 32
        );
        assert_eq!(args[4..6], [9, 0x1000]);
        assert_eq!(args[6].to_le_bytes(), KIND[..8]);
        assert_eq!(args[7].to_le_bytes(), KIND[8..]);
        assert_eq!(arguments(None, 6, (0.0, 0.0), handle, &KIND)[..2], [0, 0]);
    }
}
