//! ClientTheme between Rust and Java (5.4.3). What it changes in a batch is tested where it
//! happens, in `phoecord-android-ui`.

use super::*;

/// A change of view `id`: its background as an `int`.
fn background(id: i32, argb: u32) -> Vec<u8> {
    let key = drawing::key("background").to_le_bytes();
    let head = [&[2][..], &id.to_le_bytes(), &[1, 0], &key, &[3]].concat();
    [&head[..], &argb.to_le_bytes()].concat()
}

fn frame(ops: &[Vec<u8>]) -> Vec<u8> {
    [&DRAWING[..], &[1], &ops.concat()].concat()
}

fn holds(frame: &[u8], argb: u32) -> bool {
    // As a `long`, as our page has its colours.
    let value = [&[4][..], &i64::from(argb).to_le_bytes()].concat();
    frame.windows(value.len()).any(|w| w == value)
}

fn midnight(s: &Setup) {
    *lock(&s.script.paint) = Paint::parse("midnight");
}

#[test]
fn what_discord_draws_is_changed_from_the_next_dispatch_on() {
    let s = setup();
    let host = s.known_host(1);
    s.settings(host);
    let theirs = frame(&[background(7, 0xff1a_1a1e), background(7, 0xff58_65f2)]);
    assert!(s.invoke(host, &theirs));
    assert_eq!(s.vm.received().concat(), theirs, "off");

    midnight(&s);
    s.dispatch(1, &batch(&[b"any"]));
    assert!(s.invoke(host, &theirs));
    let changed = frame(&[background(7, 0xff16_181d), background(7, 0xff58_65f2)]);
    assert_eq!(s.vm.received(), [changed]);
    // Of what cannot be read nothing is changed.
    let unknown = [&DRAWING[..], &[1, 99], &background(7, 0xff1a_1a1e)].concat();
    assert!(s.invoke(host, &unknown));
    assert_eq!(s.vm.received(), [unknown]);

    *lock(&s.script.paint) = None;
    s.dispatch(1, &batch(&[b"any"]));
    assert!(s.invoke(host, &theirs));
    assert_eq!(s.vm.received(), [theirs]);
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn our_page_has_the_colours_and_changes_with_them() {
    const PAGE: [u32; 2] = [0xff24_2429, 0xff1c_1f26];
    let s = setup();
    let host = s.known_host(1);
    let entry = s.settings(host);
    s.dispatch(1, &batch(&[&drawing::press(entry)]));
    let page = s.vm.received().remove(0);
    assert!(holds(&page, PAGE[0]) && !holds(&page, PAGE[1]));

    // The switch that is pressed is the one of ClientTheme.
    midnight(&s);
    let row = drawing::named(&page, "phoecord.one");
    s.dispatch(1, &batch(&[&drawing::press(row)]));
    let got = s.vm.received();
    assert_eq!(got.len(), 1, "with the switch");
    assert!(holds(&got[0], PAGE[1]) && !holds(&got[0], PAGE[0]));

    // Closed and opened again.
    let back = drawing::named(&page, "phoecord.back");
    s.dispatch(1, &batch(&[&drawing::press(back)]));
    s.dispatch(1, &batch(&[&drawing::press(entry)]));
    let page = s.vm.received().remove(1);
    assert!(holds(&page, PAGE[1]) && !holds(&page, PAGE[0]));
    s.destroy(1);
}

#[test]
fn after_a_panic_discord_draws_as_before() {
    let s = setup();
    let host = s.known_host(1);
    midnight(&s);
    let entry = s.settings(host);
    s.calls.painter.break_it();
    let theirs = frame(&[background(7, 0xff1a_1a1e)]);
    assert!(s.invoke(host, &theirs));
    assert_eq!(s.vm.received(), [theirs]);
    s.dispatch(1, &batch(&[&drawing::press(entry)]));
    assert_eq!(s.vm.received().len(), 1, "the page still opens");
}
