//! Buttons on the account panel, next to the client's mute, deafen and settings buttons (#1159):
//! a small API any built-in plugin can put a switch there with, the way Vencord's
//! GameActivityToggle puts its controller there. GameActivityToggle's controller is the first.
//!
//! **Where the row is.** The client builds the account row (`account-row`: the avatar and name
//! trigger, then `account-input-pair`, `account-output-pair` and `settings`) inside the user
//! panel's stack (`user-panels-host` > `user-panels`), the `Div` the panel stack hooks already
//! hand PhoeCord once per render ([`crate::hooks::user_stack`]: the wrapper of the render's last
//! call, or the returned stack on builds without one, Stable 2.0.101989 among them). The row's own
//! render is not hooked: the buttons are pinned onto that stack ([`StackPin`]), from its bottom
//! and right edges, at the place the client's own buttons leave free on their left. The place is
//! read from the element ID recorder's dump of Stable 2.0.101989 (`element-ids.json`, serial 18,
//! 100 % zoom): the stack `user-panels-host` ends at x 337.75 and y 178.04; `mute-button` is
//! 25.3 px square at x 209.45, y 142.25, so its left edge is 128.3 px from the stack's right edge
//! and its bottom 10.5 px above the stack's bottom; the client's pairs are 6 px apart. A button
//! here is [`ICON_BUTTON`] px square, its icon centred, one more pair's width ([`PAIR`]) left of
//! the mute button's centre.
//!
//! **What a click does.** Each button stands for a plugin's on/off switch, the settings page's
//! own (`Toggles`, the settings host): a click flips it, so it goes through the same edit as
//! the switch there and `phoecord toggle <id>` (the proxy, or the engine in-process, applies the
//! new set of plugins at once; GameActivityToggle's presence is sent again with it). While the
//! plugin is on, the icon is struck through with a red line, as the client draws a muted
//! microphone.
//!
//! **Fallback.** Without the panel stack hooks (the locators missed, a hook refused) or the
//! element, style, icon or click functions, nothing is drawn and `loader.log` says why once
//! (`panel buttons: off (...)`). The account panel's quick toggles (`[plugins.quick_toggles]`,
//! 2.3.17) and `/phoecord toggle` stay the way to flip the plugin.
//!
//! **Adding a button.** One more [`PanelButton`] in [`BUTTONS`]: its plugin's id, the client
//! icon it is drawn with and the glyph drawn where the icon cannot be built. At most
//! [`MAX_BUTTONS`] are drawn; they grow leftwards from the mute button in the order listed.
//! A plugin's `showButton = false` (`[plugins.<id>]`) leaves its button out.

use crate::hooks::element::{Builders, Child, Placement};
use crate::hooks::guard::LogFn;
use crate::hooks::kit_draw::KitDraw;
use crate::hooks::user_stack::StackPin;
use crate::ui::kit::{Axis, Node, Press, Surface, Tone};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The click keys of the account panel's buttons: past the GIF picker's and the hover bar's.
pub const PANEL_BUTTON_KEYS: usize = crate::hooks::click::ROUTED_KEYS + (17 << 20);

/// The most buttons drawn: the name and the status need the rest of the row.
pub const MAX_BUTTONS: usize = 2;

/// One button: a plugin's on/off switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelButton {
    /// The plugin's id, as in `config.toml` and `phoecord toggle`.
    pub plugin: &'static str,
    /// The client icon it is drawn with (`icons/GameController.svg`).
    pub icon: &'static str,
    /// What is drawn where the icon cannot be built.
    pub glyph: &'static str,
}

/// GameActivityToggle (#1159): the client's controller, struck while the game is hidden.
pub const GAME_ACTIVITY: PanelButton = PanelButton {
    plugin: "game_activity_toggle",
    icon: "icons/GameController.svg",
    glyph: "\u{1F3AE}",
};

/// The buttons, nearest the mute button first.
pub const BUTTONS: &[PanelButton] = &[GAME_ACTIVITY];

/// A button's box: the size of the client's own on 2.0.101989 (`25.6px` in its style, 25.3 as
/// drawn), rounded up to the kit's icon button.
pub const ICON_BUTTON: f32 = crate::ui::kit::ICON_BUTTON;
/// The icon's size: the client's own panel icons are 16 px (`LottieIcon`, 15.7 as drawn).
const ICON_SIZE: f32 = 16.0;
/// The client's icon grey.
const ICON_GREY: u32 = 0x00b5_bac1;

/// The mute button's left edge from the stack's right edge, and its bottom edge from the stack's
/// bottom edge, on Stable 2.0.101989 (see the module's notes).
const MUTE_LEFT: f32 = 128.3;
const MUTE_BOTTOM: f32 = 10.5;
/// The client's button as drawn there.
const CLIENT_BUTTON: f32 = 25.3;
/// From one button's centre to the next one's on the left: one client button and the 6 px the
/// client leaves between its pairs.
const PAIR: f32 = CLIENT_BUTTON + 6.0;
/// Between two of PhoeCord's buttons.
const GAP: f32 = 0.0;

/// Where the row is pinned: its right edge so that the first button's centre is [`PAIR`] left
/// of the mute button's, vertically centred on the mute button. More buttons grow the row
/// leftwards from there.
pub fn placement() -> Placement {
    let mute_centre = MUTE_LEFT - CLIENT_BUTTON / 2.0;
    let mute_middle = MUTE_BOTTOM + CLIENT_BUTTON / 2.0;
    Placement {
        top: (mute_middle - ICON_BUTTON / 2.0).max(0.0),
        right: mute_centre + PAIR - ICON_BUTTON / 2.0,
        from_bottom: true,
        from_left: false,
    }
}

/// Whether `[plugins.<id>] showButton = false` leaves the button of `b` out.
pub fn hidden(config: &phoecord_transport::config::Config, b: &PanelButton) -> bool {
    config
        .plugins
        .get(b.plugin)
        .and_then(|t| t.get("showButton"))
        .and_then(toml::Value::as_bool)
        == Some(false)
}

/// The buttons shown with `config`, in order, at most [`MAX_BUTTONS`].
pub fn wanted(config: &phoecord_transport::config::Config) -> Vec<PanelButton> {
    BUTTONS
        .iter()
        .filter(|b| !hidden(config, b))
        .take(MAX_BUTTONS)
        .copied()
        .collect()
}

/// The plugins' switches: the settings page's.
pub trait Toggles: Send + Sync + 'static {
    /// Whether `plugin` is on now; `None` when it is not known (not loaded, the proxy not asked
    /// yet). Called on the UI thread for every draw: it must not block for long.
    fn enabled(&self, plugin: &str) -> Option<bool>;
    /// Switches `plugin` on or off, as the settings page's switch does: on the UI thread in the
    /// click's dispatch, or on a thread of PhoeCord's for clicks coalesced after it.
    fn set_enabled(&self, plugin: &str, on: bool);
}

/// The `index`th button in the state `on` (`None`: not known, drawn unstruck).
pub fn button_node(index: usize, b: &PanelButton, on: Option<bool>) -> Node {
    let icon = Node::Icon {
        path: b.icon,
        size: ICON_SIZE,
        color: ICON_GREY,
        text: b.glyph.into(),
    };
    let mut layers = vec![icon];
    if on == Some(true) {
        layers.push(Node::slash(Tone::Danger, ICON_SIZE));
    }
    Node::stack(Axis::Row, 0.0, vec![Node::stack(Axis::Row, 0.0, layers)])
        .surface(Surface::IconButton)
        .press(Press {
            id: format!("phoecord-panel-{}", b.plugin),
            key: index,
        })
}

/// The row of `buttons`, each with its state; the first is drawn rightmost (nearest the mute
/// button). `None` for none.
pub fn row(buttons: &[(PanelButton, Option<bool>)]) -> Option<Node> {
    let mut children: Vec<Node> = buttons
        .iter()
        .enumerate()
        .take(MAX_BUTTONS)
        .map(|(i, (b, on))| button_node(i, b, *on))
        .collect();
    match children.len() {
        0 => None,
        1 => children.pop(),
        _ => {
            children.reverse();
            Some(Node::row(GAP, children))
        }
    }
}

/// How long a click's flipped state is shown at most while the plugin's own has not caught up
/// (the proxy answers with the next refresh of the settings items).
const CATCH_UP: Duration = Duration::from_secs(12);
/// How long a click's state is shown whatever the plugin's own says: a read in this time may
/// still be the state from before an earlier click (the proxy applies edits in order, a refresh
/// later), and a click must never seem to be undone by it.
const SETTLE: Duration = Duration::from_secs(2);
/// Clicks this close after a change was sent are coalesced: the last one's state is sent once
/// the time is up, and only if it differs from what was sent.
const COALESCE: Duration = Duration::from_millis(400);

/// What a button has sent and still has to send.
#[derive(Clone, Copy, Debug, Default)]
struct Sending {
    /// The state the last click asked for.
    wanted: Option<bool>,
    /// The last state handed to [`Toggles::set_enabled`], and when.
    sent: Option<(bool, Instant)>,
    /// A later send of `wanted` is waiting for [`COALESCE`] to pass.
    scheduled: bool,
}

/// What to do with a click's state now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dispatch {
    /// Send it at once.
    Now(bool),
    /// Send what is wanted after this long (a send was made lately).
    After(Duration),
    /// A later send is already waiting; it will send this click's state.
    Waiting,
}

impl Sending {
    /// A click asking for `on` at `now`.
    fn click(&mut self, on: bool, now: Instant) -> Dispatch {
        self.wanted = Some(on);
        if self.scheduled {
            return Dispatch::Waiting;
        }
        match self.sent {
            Some((_, at)) if now.saturating_duration_since(at) < COALESCE => {
                self.scheduled = true;
                Dispatch::After(COALESCE - now.saturating_duration_since(at))
            }
            _ => {
                self.sent = Some((on, now));
                Dispatch::Now(on)
            }
        }
    }

    /// The waiting send is due at `now`: what is to be sent, if anything differs from the last.
    fn due(&mut self, now: Instant) -> Option<bool> {
        self.scheduled = false;
        let wanted = self.wanted?;
        if self.sent.is_some_and(|(sent, _)| sent == wanted) {
            return None;
        }
        self.sent = Some((wanted, now));
        Some(wanted)
    }
}

/// The buttons, what they read and what they draw with.
pub struct PanelButtons<T> {
    builders: Builders,
    toggles: T,
    buttons: Vec<PanelButton>,
    /// The flipped state of each button clicked lately, by its index.
    shown: Mutex<HashMap<usize, (bool, Instant)>>,
    /// What each button has sent, by its index.
    sending: Mutex<HashMap<usize, Sending>>,
    /// The entity of the account panel's view, to draw it again after a click (0: not known).
    entity: AtomicU64,
    log: LogFn,
    failed: AtomicBool,
    drew: AtomicBool,
}

impl<T: Toggles> PanelButtons<T> {
    /// # Safety
    /// `builders`, with their styling, layout, icon and click functions, are the client's own.
    pub unsafe fn new(
        builders: Builders,
        toggles: T,
        buttons: Vec<PanelButton>,
        log: LogFn,
    ) -> Arc<PanelButtons<T>> {
        Arc::new(PanelButtons {
            builders,
            toggles,
            buttons,
            shown: Mutex::new(HashMap::new()),
            sending: Mutex::new(HashMap::new()),
            entity: AtomicU64::new(0),
            log,
            failed: AtomicBool::new(false),
            drew: AtomicBool::new(false),
        })
    }

    /// The state button `index` is drawn in: the last click's for [`SETTLE`], then until the
    /// plugin's own agrees with it (or [`CATCH_UP`] passed), else the plugin's own.
    fn state(&self, index: usize) -> Option<bool> {
        let b = self.buttons.get(index)?;
        let read = self.toggles.enabled(b.plugin);
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        match shown.get(&index).copied() {
            Some((on, at)) if at.elapsed() < SETTLE => Some(on),
            Some((on, at)) if read != Some(on) && at.elapsed() < CATCH_UP => Some(on),
            Some(_) => {
                shown.remove(&index);
                read
            }
            None => read,
        }
    }

    /// A click on button `index`: flips it from the state it is drawn in, at once, and sends the
    /// change; clicks in quick succession send only the last one's state ([`COALESCE`]). No click
    /// is ever dropped. On the UI thread, in the click's dispatch.
    pub fn click(self: &Arc<Self>, index: usize, app: usize) {
        let Some(b) = self.buttons.get(index).copied() else {
            return;
        };
        let on = !self.state(index).unwrap_or(false);
        let now = Instant::now();
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(index, (on, now));
        let send = self
            .sending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(index)
            .or_default()
            .click(on, now);
        match send {
            Dispatch::Now(on) => self.send(&b, on),
            Dispatch::After(wait) => {
                let me = self.clone();
                let spawned = std::thread::Builder::new()
                    .name("phoecord-panel-button".into())
                    .spawn(move || {
                        std::thread::sleep(wait);
                        me.send_due(index);
                    });
                if spawned.is_err() {
                    // No thread: send it now rather than lose it.
                    self.send_due(index);
                }
            }
            Dispatch::Waiting => {}
        }
        (self.log)(&format!(
            "panel buttons: {} clicked {}",
            b.plugin,
            if on { "on" } else { "off" }
        ));
        self.redraw(app);
    }

    /// Sends what button `index` waits to send, if it differs from what was sent.
    fn send_due(&self, index: usize) {
        let Some(b) = self.buttons.get(index).copied() else {
            return;
        };
        let due = self
            .sending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(index)
            .or_default()
            .due(Instant::now());
        if let Some(on) = due {
            self.send(&b, on);
        }
    }

    fn send(&self, b: &PanelButton, on: bool) {
        self.toggles.set_enabled(b.plugin, on);
        (self.log)(&format!(
            "panel buttons: {} {}",
            b.plugin,
            if on { "on" } else { "off" }
        ));
    }

    /// Asks the client to draw the account panel again (GPUI may already do it after a click;
    /// this is for the builds where it does not).
    fn redraw(&self, app: usize) {
        let entity = self.entity.load(Ordering::Acquire);
        if entity != 0 && app != 0 {
            // SAFETY: called from a click, on the UI thread with the client's own app, outside a
            // draw; the id is one the client gave the panel's render.
            unsafe { crate::hooks::frames::notify(app, entity) };
        }
        crate::hooks::account::redraw(app);
    }

    /// Routes the buttons' clicks here. `false` when the route could not be made.
    pub fn route(self: &Arc<Self>) -> bool {
        let me = self.clone();
        crate::hooks::click::route(PANEL_BUTTON_KEYS, move |key, app| me.click(key, app))
    }

    fn fail(&self, why: String) {
        if !self.failed.swap(true, Ordering::AcqRel) {
            (self.log)(&format!("panel buttons: off ({why})"));
        }
    }
}

impl<T: Toggles> StackPin for PanelButtons<T> {
    unsafe fn pin(&self, stack: usize) {
        if self.failed.load(Ordering::Acquire) {
            return;
        }
        let states: Vec<(PanelButton, Option<bool>)> = (0..self.buttons.len())
            .map(|i| (self.buttons[i], self.state(i)))
            .collect();
        let Some(node) = row(&states) else {
            return;
        };
        let kit = KitDraw {
            builders: &self.builders,
            key_base: PANEL_BUTTON_KEYS,
        };
        // SAFETY: the trait's contract: the live stack `Div` of the running render, on the UI
        // thread; the builders are the client's own (`new`). The element is used once, here.
        let Some(element) = (unsafe { kit.draw(&node) }) else {
            return self.fail("the row could not be built".into());
        };
        let elements: [Child; 1] = [element];
        // SAFETY: as above.
        match unsafe { self.builders.pin_into(stack, &elements, placement()) } {
            Ok(true) => {
                if !self.drew.swap(true, Ordering::AcqRel) {
                    let at = placement();
                    (self.log)(&format!(
                        "panel buttons: {} pinned in the panel stack at bottom {} right {}",
                        states.len(),
                        at.top,
                        at.right
                    ));
                }
            }
            Ok(false) => self.fail("the stack cannot be pinned onto in this client".into()),
            Err(e) => self.fail(format!("nothing added: {e:?}")),
        }
    }
}

/// Keeps the account panel's entity for [`PanelButtons::redraw`]: `PanelView`'s render.
pub struct Entity<T>(pub Arc<PanelButtons<T>>);

impl<T: Toggles> crate::hooks::view_wrap::ViewHook for Entity<T> {
    fn after(&self, call: &crate::hooks::view_wrap::RenderCall) {
        if let Some(entity) = crate::hooks::frames::entity_of(&crate::hooks::ProcessMemory, call.cx)
        {
            self.0.entity.store(entity, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::element::stand_in;
    use phoecord_transport::config::Config;

    fn config(text: &str) -> Config {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn the_controller_is_shown_unless_show_button_is_off() {
        assert_eq!(wanted(&Config::default()), vec![GAME_ACTIVITY]);
        assert_eq!(
            wanted(&config(
                "[plugins.game_activity_toggle]\nenabled = true\nshowButton = true"
            )),
            vec![GAME_ACTIVITY]
        );
        assert!(
            wanted(&config(
                "[plugins.game_activity_toggle]\nenabled = true\nshowButton = false"
            ))
            .is_empty()
        );
    }

    #[test]
    fn the_button_sits_left_of_the_mute_button_on_its_line() {
        let at = placement();
        assert!(at.from_bottom && !at.from_left);
        // Its centre one pair left of the mute button's centre.
        let centre = at.right + ICON_BUTTON / 2.0;
        assert!((centre - (MUTE_LEFT - CLIENT_BUTTON / 2.0 + PAIR)).abs() < 0.01);
        // Its middle on the mute button's middle.
        let middle = at.top + ICON_BUTTON / 2.0;
        assert!((middle - (MUTE_BOTTOM + CLIENT_BUTTON / 2.0)).abs() < 0.01);
        // Clear of the mute button: its right edge left of the mute button's left edge.
        assert!(at.right > MUTE_LEFT);
    }

    #[test]
    fn the_icon_is_struck_only_while_the_plugin_is_on() {
        let slashed = |on| format!("{:?}", button_node(0, &GAME_ACTIVITY, on)).contains("Slash");
        assert!(slashed(Some(true)));
        assert!(!slashed(Some(false)));
        assert!(!slashed(None));
        let shown = format!("{:?}", button_node(0, &GAME_ACTIVITY, Some(false)));
        assert!(shown.contains("icons/GameController.svg"), "{shown}");
        assert!(
            shown.contains("phoecord-panel-game_activity_toggle"),
            "{shown}"
        );
    }

    #[test]
    fn no_button_no_row() {
        assert_eq!(row(&[]), None);
        assert!(row(&[(GAME_ACTIVITY, Some(true))]).is_some());
    }

    /// A plugin switch that remembers what it was set to.
    #[derive(Default)]
    struct Switch {
        on: Mutex<Option<bool>>,
        set: Mutex<Vec<(String, bool)>>,
    }

    impl Toggles for Arc<Switch> {
        fn enabled(&self, _plugin: &str) -> Option<bool> {
            *self.on.lock().unwrap()
        }

        fn set_enabled(&self, plugin: &str, on: bool) {
            self.set.lock().unwrap().push((plugin.into(), on));
        }
    }

    fn buttons(on: Option<bool>) -> (Arc<PanelButtons<Arc<Switch>>>, Arc<Switch>) {
        let switch = Arc::new(Switch::default());
        *switch.on.lock().unwrap() = on;
        let log: LogFn = Arc::new(|_: &str| {});
        // SAFETY: the stand-in builders; nothing is pinned into a client.
        let buttons = unsafe {
            PanelButtons::new(stand_in::BUILDERS, switch.clone(), vec![GAME_ACTIVITY], log)
        };
        (buttons, switch)
    }

    #[test]
    fn a_click_flips_the_plugin_and_shows_the_flip_until_it_catches_up() {
        let (buttons, switch) = buttons(Some(false));
        buttons.click(0, 0);
        assert_eq!(
            *switch.set.lock().unwrap(),
            [("game_activity_toggle".to_string(), true)]
        );
        // The plugin still reads off: the click's state is shown.
        assert_eq!(buttons.state(0), Some(true));
        // A stale read right after the click does not undo it.
        *switch.on.lock().unwrap() = Some(false);
        assert_eq!(buttons.state(0), Some(true));
        // Past the settling time, once it caught up: its own state from then on.
        let past = Instant::now() - SETTLE;
        buttons.shown.lock().unwrap().insert(0, (true, past));
        *switch.on.lock().unwrap() = Some(true);
        assert_eq!(buttons.state(0), Some(true));
        *switch.on.lock().unwrap() = Some(false);
        assert_eq!(buttons.state(0), Some(false));
    }

    /// The live report: a second click 8 s after the first, while the plugin's state had not
    /// caught up, must still switch it back.
    #[test]
    fn a_second_click_before_the_state_caught_up_is_not_lost() {
        let (buttons, switch) = buttons(Some(false));
        buttons.click(0, 0);
        // 8 s later, the proxy still reads the old state.
        let earlier = Instant::now() - Duration::from_secs(8);
        buttons.shown.lock().unwrap().insert(0, (true, earlier));
        buttons.sending.lock().unwrap().get_mut(&0).unwrap().sent = Some((true, earlier));
        buttons.click(0, 0);
        assert_eq!(
            *switch.set.lock().unwrap(),
            [
                ("game_activity_toggle".to_string(), true),
                ("game_activity_toggle".to_string(), false)
            ]
        );
        assert_eq!(buttons.state(0), Some(false));
    }

    #[test]
    fn rapid_clicks_send_the_first_at_once_and_the_last_after() {
        let t = Instant::now();
        let mut s = Sending::default();
        assert_eq!(s.click(true, t), Dispatch::Now(true));
        let ms = Duration::from_millis;
        assert_eq!(
            s.click(false, t + ms(100)),
            Dispatch::After(COALESCE - ms(100))
        );
        assert_eq!(s.click(true, t + ms(150)), Dispatch::Waiting);
        assert_eq!(s.click(false, t + ms(200)), Dispatch::Waiting);
        // The last click wanted off, which differs from the on sent: sent.
        assert_eq!(s.due(t + COALESCE), Some(false));
        // Clicks that come back to what was sent send nothing more.
        let t = t + COALESCE;
        assert_eq!(
            s.click(true, t + ms(10)),
            Dispatch::After(COALESCE - ms(10))
        );
        assert_eq!(s.click(false, t + ms(20)), Dispatch::Waiting);
        assert_eq!(s.due(t + COALESCE), None);
        // A click well after is sent at once.
        assert_eq!(s.click(true, t + COALESCE * 3), Dispatch::Now(true));
    }

    #[test]
    fn coalesced_clicks_reach_the_plugin_in_the_end() {
        let (buttons, switch) = buttons(Some(false));
        buttons.click(0, 0);
        buttons.click(0, 0);
        buttons.click(0, 0);
        // Shown at once: on, off, on.
        assert_eq!(buttons.state(0), Some(true));
        assert_eq!(switch.set.lock().unwrap().len(), 1, "the first, at once");
        std::thread::sleep(COALESCE + Duration::from_millis(300));
        // The last state (on) was already sent: nothing more.
        assert_eq!(switch.set.lock().unwrap().len(), 1);
        buttons.click(0, 0);
        std::thread::sleep(COALESCE + Duration::from_millis(300));
        let set = switch.set.lock().unwrap();
        assert_eq!(
            set.last(),
            Some(&("game_activity_toggle".to_string(), false))
        );
    }

    #[test]
    fn a_click_on_an_unknown_state_switches_the_plugin_on() {
        let (buttons, switch) = buttons(None);
        buttons.click(0, 0);
        assert_eq!(
            *switch.set.lock().unwrap(),
            [("game_activity_toggle".to_string(), true)]
        );
        buttons.click(7, 0);
        assert_eq!(switch.set.lock().unwrap().len(), 1, "no such button");
    }
}
