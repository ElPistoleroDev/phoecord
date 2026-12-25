//! A card that calls the user ([`phoecord_core::Modal::calls`], WaitForSlot's "there is room"): two
//! soft notes on the output device, and a system notification while Discord is not the window in
//! front. Where the notes cannot be played or the window in front cannot be told, the system
//! notification comes always, with the system's own sound.

use phoecord_core::{Modal, ModalItem};

/// What the system notification says: the card's title and its texts.
pub fn text_of(card: &Modal) -> (String, String) {
    let lines = card.body.iter().filter_map(|item| match item {
        ModalItem::Text(t) | ModalItem::Muted(t) | ModalItem::Alert(t) => Some(t.as_str()),
        _ => None,
    });
    (card.title.clone(), lines.collect::<Vec<_>>().join("\n"))
}

/// Calls the user to a card that was just opened.
pub fn call(title: &str, text: &str) {
    play();
    if !in_front() {
        phoecord_transport::host::desktop_notify(title, text);
    }
}

#[cfg(all(windows, feature = "dll"))]
fn in_front() -> bool {
    crate::hooks::modal::in_front()
}

#[cfg(not(all(windows, feature = "dll")))]
fn in_front() -> bool {
    false
}

#[cfg(all(windows, target_arch = "x86_64", feature = "dll", not(test)))]
fn play() {
    let samples = notes(phoecord_plugins::soundboard_sound::RATE);
    crate::custom_sounds::play_samples(samples, 1.0);
}

#[cfg(not(all(windows, target_arch = "x86_64", feature = "dll", not(test))))]
fn play() {}

/// Two notes, a fifth apart, the second a little later; each fades out.
#[cfg(any(test, all(windows, target_arch = "x86_64", feature = "dll")))]
fn notes(rate: u32) -> Vec<[f32; 2]> {
    const LONG: f32 = 0.7;
    const LOUD: f32 = 0.18;
    let rate = rate as f32;
    let note = |t: f32, from: f32, hertz: f32| {
        let t = t - from;
        if t < 0.0 {
            return 0.0;
        }
        // A short rise, so that it does not click.
        let shape = (t / 0.01).min(1.0) * (-6.0 * t).exp();
        (t * hertz * std::f32::consts::TAU).sin() * shape
    };
    (0..(LONG * rate) as usize)
        .map(|i| {
            let t = i as f32 / rate;
            let end = ((LONG - t) / 0.05).min(1.0);
            let s = (note(t, 0.0, 587.33) + note(t, 0.14, 880.0)) * LOUD * end;
            [s, s]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notification_says_what_the_card_says() {
        let card = Modal::new("m", "Room in Lobby")
            .text("4 of 5")
            .with(ModalItem::Muted("Server".into()))
            .field("f", "not this")
            .as_card(true);
        assert_eq!(
            text_of(&card),
            ("Room in Lobby".into(), "4 of 5\nServer".into())
        );
    }

    #[test]
    fn the_notes_are_short_never_clip_and_end_in_silence() {
        let samples = notes(48_000);
        assert_eq!(samples.len(), 33_600);
        assert!(samples.iter().all(|s| s[0].abs() < 0.4 && s[0] == s[1]));
        assert!(samples.iter().any(|s| s[0].abs() > 0.05));
        assert!(samples[0][0] == 0.0 && samples[33_599][0].abs() < 0.001);
    }
}
