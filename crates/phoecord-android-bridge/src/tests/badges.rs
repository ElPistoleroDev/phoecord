//! PhoeCord's badges (5.4.3) through the bridge: into Discord's own row of the profile answer.

use super::*;
use phoecord_plugins::global_badges::{GlobalBadges, KEY, PAGE};
use std::sync::Mutex;

const LIST: &str = "https://raw.githubusercontent.com/phoecord/phoecord-badges/main/badges.json";
/// Somebody with a badge: the first of the published list's keys, and the id it is made from.
const WITH: (&str, u64) = ("ae4b59565b1169799b80ab0065486efd", 1219803151180370021);

fn badges(calls: Arc<Mutex<Vec<String>>>) -> Test {
    let net = Asks::new(|plugin, _| plugin == "global_badges").with_fetch(Box::new(move |call| {
        assert_eq!((call.method, call.body.is_none()), ("GET", true));
        calls.lock().unwrap().push(call.url);
        let list = json!({"version": 1, "users": {WITH.0: ["user", "developer"]}});
        Ok(crate::Fetched {
            status: 200,
            headers: vec![("content-type".into(), "text/plain; charset=utf-8".into())],
            body: list.to_string().into_bytes(),
        })
    }));
    let mut test = Test::asking(vec![Box::new(GlobalBadges::on_android())], net);
    test.bridge.engine.shared.config_path = test.dir.join("config.toml");
    test
}

#[test]
fn a_profile_gets_our_badges_behind_discords() {
    let calls = Arc::default();
    let test = badges(Arc::clone(&calls));
    test.passes(ready(ME, 10));
    test.while_asking(|_| ());
    assert_eq!(*calls.lock().unwrap(), [LIST]);

    let discords = json!({
        "id": "premium", "description": "Subscriber", "icon": "2ba85e8026a8614b640c2837bcdfe21b",
        "link": "https://discord.com/settings/premium",
    });
    let profile = json!({"user": {"id": "1"}, "badges": [discords], "premium_type": 2});
    let new = test.answered(
        &format!("/users/{}/profile?with_mutual_guilds=true", WITH.1),
        &profile,
    );
    let own = |kind: &str, name: &str, emoji: &str| {
        json!({
            "id": format!("phoecord_{kind}"), "description": name,
            "icon": format!("../emojis/{emoji}"), "link": PAGE,
        })
    };
    let mut expected = profile.clone();
    expected["badges"] = json!([
        discords,
        own("developer", "PhoeCord Developer", "1586160876925227140"),
        own("user", "PhoeCord User", "1586160874018840677"),
    ]);
    assert_eq!(new, expected);
    assert_eq!(new.get(KEY), None);

    // Nobody else has one, and looking at profiles asks nothing.
    assert_eq!(test.answered("/users/7/profile", &profile), profile);
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[test]
fn switched_off_nothing_is_asked_and_nothing_changed() {
    let calls = Arc::default();
    let test = badges(Arc::clone(&calls));
    test.bridge.switch("global_badges", false).unwrap();
    test.passes(ready(ME, 10));
    let profile = json!({"badges": []});
    let path = format!("/users/{}/profile", WITH.1);
    assert_eq!(test.answered(&path, &profile), profile);
    assert_eq!(test.bridge.next_asking(), None);

    // Switched on without a new connection: the first profile fetches the list, the next has it.
    test.bridge.switch("global_badges", true).unwrap();
    assert_eq!(test.answered(&path, &profile), profile);
    test.while_asking(|_| ());
    let new = test.answered(&path, &profile);
    assert_eq!(new["badges"].as_array().unwrap().len(), 2);
    assert_eq!(calls.lock().unwrap().len(), 1);
}
