//! The built-in ports of three BetterDiscord themes: Dark Matter (`themes/dark-matter.toml`),
//! Discord+ (`themes/discord-plus.toml`) and NotAnotherAnimeTheme
//! (`themes/not-another-anime-theme.toml`). Each reads with no problem, every selector matches an
//! element path recorded on a live client for the earlier ports, and its texts are readable: at
//! least 4.5:1 (WCAG AA) on the panels they are read on, also with a white picture behind them.

use super::elements::selector::Target;
use super::midnight_elements::{matches, matches_last, paths};
use super::parse::{hsla_to_rgb8, parse_color};
use super::{Picture, Theme};

const DARK_MATTER: &str = include_str!("../../../../themes/dark-matter.toml");
const DISCORD_PLUS: &str = include_str!("../../../../themes/discord-plus.toml");
const ANIME: &str = include_str!("../../../../themes/not-another-anime-theme.toml");

const THEMES: [(&str, &str); 3] = [
    ("Dark Matter", DARK_MATTER),
    ("Discord+", DISCORD_PLUS),
    ("NotAnotherAnimeTheme", ANIME),
];

/// The paths recorded for the earlier ports (Stable 2.0.101321, 2.0.101652 and 2.0.101989).
const RECORDED: [&str; 5] = [
    include_str!("midnight/element-paths.txt"),
    include_str!("clearvision/element-paths.txt"),
    include_str!("cyberpunk/element-paths.txt"),
    include_str!("modern_glass/element-paths.txt"),
    super::builtin_101989::PATHS,
];

fn theme(text: &str) -> Theme {
    let (theme, problems) = Theme::from_toml(text, "x").expect("a theme");
    assert!(problems.is_empty(), "{problems:?}");
    theme
}

#[test]
fn the_three_read_with_no_problem() {
    for (name, text) in THEMES {
        let theme = theme(text);
        assert_eq!(theme.name, name);
        assert!(theme.colors.len() > 100, "{name}: {}", theme.colors.len());
        let elements = theme.elements.expect("an [elements] table");
        assert!(
            elements.problems.is_empty(),
            "{name}: {:?}",
            elements.problems
        );
    }
}

/// Only Discord+ names a picture: its author drew it. The other two's are not theirs to give.
#[test]
fn only_discord_plus_has_a_picture() {
    assert_eq!(
        theme(DISCORD_PLUS)
            .background
            .expect("a [background]")
            .image,
        Some(Picture::Url("https://i.imgur.com/3AiL3yN.png".into()))
    );
    for text in [DARK_MATTER, ANIME] {
        assert!(theme(text).background.is_none());
        // What their files tell the user to do for a picture of their own reads as well.
        let own = text
            .replace("# [background]", "[background]")
            .replace("# image = ", "image = ");
        assert!(theme(&own).background.is_some());
        assert_eq!(var(text, "window")[3], 255);
    }
}

#[test]
fn every_selector_matches_a_recorded_path() {
    let recorded: Vec<Vec<&str>> = RECORDED.into_iter().flat_map(paths).collect();
    for (name, text) in THEMES {
        let elements = theme(text).elements.expect("an [elements] table");
        let unmatched: Vec<String> = elements
            .dark
            .rules
            .iter()
            .filter(|rule| !recorded.iter().any(|path| matches(rule, path)))
            .map(|rule| format!("{:?}", rule.selector))
            .collect();
        assert!(unmatched.is_empty(), "{name}: no path for {unmatched:#?}");
    }
}

/// The typing row's empty slot (2.0.101989) is no message box: no rule styles it.
#[test]
fn the_typing_rows_slot_is_left_alone() {
    let slot = "app-body > div > chat-pane > div:nth-child(3) > composer-area > div:nth-child(3)";
    let slot: Vec<&str> = slot.split(" > ").collect();
    for (name, text) in THEMES {
        let elements = theme(text).elements.expect("an [elements] table");
        let hit = elements
            .dark
            .rules
            .iter()
            .any(|rule| rule.target() == Target::Div && matches_last(rule, &slot));
        assert!(!hit, "{name}");
    }
}

/// The colour a theme's own CSS variable holds.
fn var(text: &str, name: &str) -> [u8; 4] {
    let start = format!("    --{name}: ");
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix(start.as_str()))
        .unwrap_or_else(|| panic!("--{name}"));
    hsla_to_rgb8(parse_color(line.trim_end_matches(';')).expect("a colour"))
}

/// `top` painted over `under`.
fn over(under: [f64; 3], top: [u8; 4]) -> [f64; 3] {
    let a = f64::from(top[3]) / 255.0;
    std::array::from_fn(|i| under[i] * (1.0 - a) + f64::from(top[i]) * a)
}

fn ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
    let pack = |c: [f64; 3]| {
        c.iter()
            .fold(0u32, |rgb, v| (rgb << 8) | (v.round() as u32).min(255))
    };
    crate::ui::contrast::ratio(pack(a), pack(b))
}

#[test]
fn every_text_reads_on_its_panels() {
    const WHITE: [f64; 3] = [255.0; 3];
    const TEXTS: [&str; 11] = [
        "text-strong",
        "text-default",
        "text-subtle",
        "text-muted",
        "chat-text-muted",
        "channels-default",
        "interactive-text-default",
        "interactive-text-hover",
        "redesign-channel-name-muted-text",
        "input-placeholder-text-default",
        "text-link",
    ];
    let shade = [0, 0, 0, 0xcc];
    let mut low: Vec<String> = Vec::new();
    for (name, text) in THEMES {
        let theme = theme(text);
        let token = |key: &str| hsla_to_rgb8(theme.colors[key]);
        let window = over(WHITE, var(text, "window"));
        // The panels, over the theme's own window and over a white picture (behind the shade the
        // files without one tell to use).
        let mut panels: Vec<(String, [f64; 3])> = Vec::new();
        let (shades, windows): (&[&str], _) = match name {
            "Dark Matter" => (
                &["rail", "list", "chat", "header", "members"],
                vec![window, over(WHITE, shade)],
            ),
            "Discord+" => (&["panel", "chat", "solid"], vec![window]),
            _ => (&["box"], vec![window, over(WHITE, shade)]),
        };
        for (i, back) in windows.into_iter().enumerate() {
            if name == "NotAnotherAnimeTheme" {
                panels.push((format!("window {i}"), back));
            }
            for shade in shades {
                panels.push((format!("--{shade} {i}"), over(back, var(text, shade))));
            }
        }
        // Rows and fields on a panel; popouts lie over the chat.
        let mut backs = panels.clone();
        for (on, panel) in &panels {
            for key in [
                "interactive-background-hover",
                "interactive-background-selected",
                "message-background-hover",
                "message-mentioned-background-default",
                "input-background-default",
                "card-background-default",
                "embed-background",
                "background-code",
                "background-surface-high",
                "background-surface-highest",
            ] {
                backs.push((format!("{key} on {on}"), over(*panel, token(key))));
            }
        }
        let mut check = |key: &str, on: &str, back: [f64; 3]| {
            let got = ratio(over(back, token(key)), back);
            if got < 4.5 {
                low.push(format!("{name}: {key} on {on}: {got:.2}"));
            }
        };
        for (on, back) in &backs {
            for key in TEXTS {
                check(key, on, *back);
            }
        }
        for (on, panel) in &panels {
            for (key, fill) in [
                (
                    "control-primary-text-default",
                    "control-primary-background-default",
                ),
                (
                    "control-primary-text-hover",
                    "control-primary-background-hover",
                ),
                (
                    "control-secondary-text-default",
                    "control-secondary-background-default",
                ),
                (
                    "control-secondary-text-hover",
                    "control-secondary-background-hover",
                ),
                ("badge-primary-text", "badge-primary-background"),
                ("badge-notification-text", "badge-notification-background"),
                (
                    "control-critical-primary-text-default",
                    "control-critical-primary-background-default",
                ),
                ("notice-text-critical", "notice-background-critical"),
                ("reaction-text-default", "reaction-background-default"),
                (
                    "reaction-text-reacted-default",
                    "reaction-background-reacted-default",
                ),
                ("mention-foreground", "mention-background"),
            ] {
                check(key, &format!("{fill} on {on}"), over(*panel, token(fill)));
            }
        }
    }
    assert!(low.is_empty(), "{low:#?}");
}
