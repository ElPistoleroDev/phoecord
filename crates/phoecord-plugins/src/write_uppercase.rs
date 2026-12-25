//! WriteUppercase: the first letter of each sentence you send becomes a capital (BetterDiscord:
//! WriteUpperCase, Equicord: WriteUpperCase).
//!
//! After the behaviour of BetterDiscord's plugin and Equicord's
//! `src/equicordplugins/writeUpperCase` (GPL-3.0-or-later, Copyright (c) 2023 Vendicated and
//! contributors; authors Samwich, KrystalSkull); [`capitalize`] is written anew, as theirs also
//! change links, abbreviations and names such as "iPhone".
//!
//! Sent and edited messages, on the way out. It runs after TextReplace and the other plugins that
//! rewrite the text, so what a rule wrote starts with a capital too; a rule that writes a word with
//! a capital inside it ("iPhone") is left as written.
//!
//! What stays as typed: links, mentions, code, commands (`/`) and words such as "file.txt"; a word
//! with a capital or a digit in it; what goes on after "...", after an abbreviation
//! ([`ABBREVIATIONS`]) or after a number with a dot ("1. apples"); a word of `skipWords`. Where it
//! is not clear that a sentence ended (`"What?" he asked`), nothing changes.
//!
//! Settings: `everyLine` (off): each new line starts with a capital too; `skipWords`: a list of
//! words never changed. In Turkish (PhoeCord's language) "i" becomes "İ".

use crate::text_replace::is_message_send;
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use std::collections::HashSet;

pub const PLUGIN_ID: &str = "write_uppercase";
pub const EVERY_LINE: &str = "everyLine";
pub const SKIP_WORDS: &str = "skipWords";

/// Words whose dot does not end a sentence, in lower case and without that dot. Single letters
/// ("J. Smith", "т. е.") and words such as "e.g" or "p.m" ([`dotted_letters`]) need no entry.
const ABBREVIATIONS: &[&str] = &[
    // English
    "approx", "etc", "fig", "vs", "mr", "mrs", "ms", "dr", "prof", "st", "jr", "sr", "inc", "ltd",
    // Russian
    "др", "пр", "см", "ср", "стр", "ул", "руб", "коп", "напр", "тыс", "млн", "млрд", "мин", "сек",
    "гг", "вв", "проф", // Polish
    "np", "itd", "itp", "tzn", "tj", "ul", "godz", "tzw", "wg", "zob", "nr", "str",
    // Spanish
    "ej", "sra", "dra", "ud", "uds", "pág", "núm", "aprox", // Turkish
    "vb", "örn", "bkz", "yy", "sn", "cad", "sok",
];

/// How [`capitalize`] works.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Each new line starts a sentence.
    pub every_line: bool,
    /// Words never changed, in lower case.
    pub skip: HashSet<String>,
    /// "i" becomes "İ".
    pub turkish: bool,
}

impl Options {
    fn read(host: &dyn Host) -> Options {
        let skip = match host.setting(SKIP_WORDS) {
            Some(Val::List(words)) => words
                .iter()
                .filter_map(Val::as_str)
                .map(|w| w.trim().to_lowercase())
                .filter(|w| !w.is_empty())
                .collect(),
            _ => HashSet::new(),
        };
        Options {
            every_line: host
                .setting(EVERY_LINE)
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            skip,
            turkish: host.t("write-uppercase-letters", &[]) == "tr",
        }
    }
}

/// `text` with the first letter of each sentence made a capital.
pub fn capitalize(text: &str, options: &Options) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    if text.trim_start().starts_with('/') {
        return text.to_string();
    }
    // The next word starts a sentence.
    let mut start = true;
    // Nothing but spaces so far on this line.
    let mut line_start = true;
    let mut parens = 0i32;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            if c == '\n' {
                line_start = true;
                start |= options.every_line;
            }
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let token = Token::read(rest);
        let body = &rest[..token.len];
        rest = &rest[token.len..];
        // A dash after "What?" brings the speaker, not a new sentence.
        let dash = body.chars().all(|c| matches!(c, '-' | '–' | '—'));
        if dash && !line_start {
            start = false;
        }
        line_start = false;
        match token.kind {
            Kind::Blank => {
                out.push_str(body);
                continue;
            }
            // Its letters stay; its end may still end a sentence.
            Kind::Opaque => {
                out.push_str(body);
                start = false;
            }
            Kind::Word { at } => {
                match start.then(|| raised(body, at, options)).flatten() {
                    Some((upper, after)) => {
                        out.push_str(&body[..at]);
                        out.push(upper);
                        out.push_str(&body[after..]);
                    }
                    None => out.push_str(body),
                }
                start = false;
            }
            Kind::Sign => out.push_str(body),
        }
        match ends_sentence(body, token.tail, &mut parens) {
            Some(ended) => start = ended,
            None if token.kind != Kind::Sign => start = false,
            None => {}
        }
    }
    out
}

/// What one run of characters without a space is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A word whose first letter is at `at`, after nothing but quotes, brackets and markdown.
    Word { at: usize },
    /// No letter or digit in it: a list's "-", a quote's ">", an emoji, ":)".
    Sign,
    /// A code block or a custom emoji: as if it were not there.
    Blank,
    /// Something never changed that takes a sentence's first place: a link, a mention, code.
    Opaque,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Token {
    len: usize,
    kind: Kind,
    /// Where the signs after its last letter begin.
    tail: usize,
}

/// What may stand before a sentence's first letter in the same word.
fn opens(c: char) -> bool {
    matches!(
        c,
        '*' | '_' | '~' | '|' | '"' | '\'' | '“' | '‘' | '„' | '«' | '(' | '[' | '¿' | '¡'
    )
}

impl Token {
    /// The token `text`, which starts with no space, begins with.
    fn read(text: &str) -> Token {
        if let Some((len, kind)) = span(text).filter(|&(_, kind)| kind == Kind::Blank) {
            // What is written right behind it is a token of its own.
            return Token {
                len,
                kind,
                tail: len,
            };
        }
        let mut len = 0;
        let mut tail = 0;
        let mut first = None;
        let mut opaque = false;
        let mut opening = true;
        while let Some(c) = text[len..].chars().next().filter(|c| !c.is_whitespace()) {
            if let Some((skip, kind)) = span(&text[len..]) {
                if kind == Kind::Blank {
                    break;
                }
                opaque |= first.is_none();
                len += skip;
                tail = len;
                opening = false;
                continue;
            }
            if c.is_alphanumeric() {
                if first.is_none() && !opaque {
                    // "!play", ":p", "$5" and "@Bob" do not start with a letter.
                    if opening {
                        first = Some(len);
                    } else {
                        opaque = true;
                    }
                }
                tail = len + c.len_utf8();
            } else if !opens(c) && first.is_none() {
                opening = false;
            }
            len += c.len_utf8();
        }
        let kind = match first {
            _ if opaque => Kind::Opaque,
            Some(at) => Kind::Word { at },
            None => Kind::Sign,
        };
        Token { len, kind, tail }
    }
}

/// The code, mention, emoji or masked link `text` begins with: its length and what it counts as.
fn span(text: &str) -> Option<(usize, Kind)> {
    let first = text.chars().next()?;
    match first {
        '`' => {
            let ticks = text.len() - text.trim_start_matches('`').len();
            let fence = &text[..ticks];
            let block = ticks >= 3;
            match text[ticks..].find(fence) {
                Some(end) => {
                    let kind = if block { Kind::Blank } else { Kind::Opaque };
                    Some((ticks + end + ticks, kind))
                }
                // A block left open runs to the end.
                None if block => Some((text.len(), Kind::Blank)),
                None => None,
            }
        }
        '<' => {
            let end = text.find(['>', ' ', '\n'])?;
            let inside = text[1..].get(..end - 1)?;
            if text.as_bytes()[end] != b'>' || inside.is_empty() {
                return None;
            }
            let emoji = inside.starts_with(':') || inside.starts_with("a:");
            Some((end + 1, if emoji { Kind::Blank } else { Kind::Opaque }))
        }
        '[' => {
            let line = text.split('\n').next()?;
            let middle = line.find("](")?;
            // "[a] [b](c)": the first bracket is closed before.
            if line[..middle].contains(']') {
                return None;
            }
            let end = line[middle..].find(')')?;
            Some((middle + end + 1, Kind::Opaque))
        }
        _ => None,
    }
}

/// The capital for the word of `body` that starts at `at`, and where the rest goes on; `None`
/// when the word stays as it is.
fn raised(body: &str, at: usize, options: &Options) -> Option<(char, usize)> {
    let first = body[at..].chars().next()?;
    if !first.is_lowercase() {
        return None;
    }
    let mut word_end = body.len();
    let mut chars = body[at..].char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c.is_alphanumeric() || matches!(c, '\'' | '’' | '-') {
            continue;
        }
        word_end = word_end.min(at + i);
        // "node.js", "me@x.com", "a/b", "x=1", "https://…": no sentence starts so.
        let inner = chars.peek().is_some_and(|&(_, n)| n.is_alphanumeric());
        let joins = matches!(c, '.' | '@' | '/' | '\\' | ':' | '=' | '_' | '#' | '&');
        if (joins && inner) || body[at + i..].starts_with("://") {
            return None;
        }
    }
    let word = body[at..word_end].trim_end_matches(['\'', '’', '-']);
    if word.chars().any(|c| c.is_uppercase() || c.is_numeric())
        || options.skip.contains(&word.to_lowercase())
    {
        return None;
    }
    let upper = if options.turkish && first == 'i' {
        'İ'
    } else {
        let mut upper = first.to_uppercase();
        let one = upper.next()?;
        // "ß" has no capital of one letter.
        if upper.next().is_some() || one == first {
            return None;
        }
        one
    };
    Some((upper, at + first.len_utf8()))
}

/// Whether a sentence ends with `body`, whose last letter or digit is before `tail`: `None` when
/// its signs say nothing of it.
fn ends_sentence(body: &str, tail: usize, parens: &mut i32) -> Option<bool> {
    let mut depth = *parens;
    for c in body.chars() {
        match c {
            '(' => *parens += 1,
            ')' => *parens = (*parens - 1).max(0),
            _ => {}
        }
    }
    depth += body[..tail].matches('(').count() as i32;
    let signs = &body[tail..];
    let last = signs.rfind(['.', '!', '?', '…'])?;
    let after = &signs[last..];
    // "etc.," goes on, and so may what follows a quote or a bracket.
    let quoted = after
        .chars()
        .any(|c| matches!(c, ',' | ';' | ':' | '"' | '\'' | '”' | '’' | '»' | '“'));
    // A ")" with none open is a smile.
    if quoted || (after.contains(')') && depth > 0) {
        return Some(false);
    }
    if signs.contains('…') || signs.contains("..") {
        return Some(false);
    }
    if signs.contains(['!', '?']) {
        return Some(true);
    }
    // The word before a single dot.
    let word = body[..tail]
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    if word.is_empty() {
        // ".", or a dot behind an emoji.
        return Some(tail > 0);
    }
    let number = word.chars().all(|c| c.is_numeric() || c == '.');
    // One letter; "я" ends sentences in Russian.
    let letter = word.chars().count() == 1 && word != "я";
    Some(!(number || letter || dotted_letters(&word) || ABBREVIATIONS.contains(&word.as_str())))
}

/// "e.g", "p.m", "m.in", "т.е": parts of one or two letters joined by dots.
fn dotted_letters(word: &str) -> bool {
    word.contains('.')
        && word.split('.').all(|part| {
            (1..=2).contains(&part.chars().count()) && part.chars().all(char::is_alphabetic)
        })
}

pub struct WriteUppercase {
    manifest: Manifest,
}

impl WriteUppercase {
    pub fn new() -> WriteUppercase {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "WriteUppercase",
            env!("CARGO_PKG_VERSION"),
            "Starts each sentence you send with a capital letter",
        );
        m.authors = vec!["Cheterin Group".into()];
        m.vencord = Some("WriteUpperCase".into());
        WriteUppercase { manifest: m }
    }
}

impl Default for WriteUppercase {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for WriteUppercase {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        matches!(event, EventKind::RestRequest { method, route } if is_message_send(method, route))
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        let Event::RestRequest {
            method,
            route,
            body: Some(body),
        } = event
        else {
            return Verdict::Pass;
        };
        if !is_message_send(method, route) {
            return Verdict::Pass;
        }
        let Some(content) = body.get_mut("content") else {
            return Verdict::Pass;
        };
        let Some(old) = content.as_str() else {
            return Verdict::Pass;
        };
        let new = capitalize(old, &Options::read(host));
        if new == old {
            return Verdict::Pass;
        }
        *content = content.str_like(&new);
        Verdict::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Cfg, Rec, j};

    fn cap(text: &str) -> String {
        capitalize(text, &Options::default())
    }

    fn same(texts: &[&str]) {
        for text in texts {
            assert_eq!(cap(text), *text);
        }
    }

    #[test]
    fn each_sentence_starts_with_a_capital() {
        assert_eq!(
            cap("hello there. how are you? fine!"),
            "Hello there. How are you? Fine!"
        );
        assert_eq!(
            cap("привет! как дела? это я. он тут"),
            "Привет! Как дела? Это я. Он тут"
        );
        assert_eq!(
            cap("łódź jest ładna. świetnie"),
            "Łódź jest ładna. Świetnie"
        );
        assert_eq!(cap("¿qué tal? ¡ñandú! él sí"), "¿Qué tal? ¡Ñandú! Él sí");
        assert_eq!(
            cap("привет) как дела!) что нового"),
            "Привет) как дела!) Что нового"
        );
        assert_eq!(cap("one.\ntwo"), "One.\nTwo");
        assert_eq!(cap("what?! no"), "What?! No");
        same(&["", "  ", "Already. Fine.", "你好。朋友", "ßa"]);
    }

    #[test]
    fn markdown_quotes_and_emoji_stand_before_the_first_letter() {
        assert_eq!(
            cap("**bold** move. ||secret||"),
            "**Bold** move. ||Secret||"
        );
        assert_eq!(cap("> quoted"), "> Quoted");
        assert_eq!(cap("- item"), "- Item");
        assert_eq!(cap("# title"), "# Title");
        assert_eq!(cap("«так» и есть"), "«Так» и есть");
        assert_eq!(cap("😀 hi! 😀 there"), "😀 Hi! 😀 There");
        assert_eq!(
            cap("<:ok:123> hi. <a:b:1> yes"),
            "<:ok:123> Hi. <a:b:1> Yes"
        );
        assert_eq!(cap("<:ok:123>hi"), "<:ok:123>Hi");
        assert_eq!(cap("hi! :) there"), "Hi! :) There");
    }

    #[test]
    fn links_mentions_code_and_commands_stay() {
        same(&[
            "https://example.com/a.b is it",
            "<https://example.com> is it",
            "example.com is down",
            "me@example.com wrote",
            "[some text](https://x.y) here",
            "<@123> is late",
            "@bob is late",
            "#general is there",
            "`let x = a. b` is code",
            "```rust\nfn main() {}. x\n```",
            "```\nopen. block",
            "/shrug hello. there",
            "!play some song",
            ":p nice",
            "node.js rocks",
            "src/main.rs is it",
        ]);
        assert_eq!(cap("see https://a.b/c. next"), "See https://a.b/c. Next");
        assert_eq!(cap("run `a. b`. then"), "Run `a. b`. Then");
        assert_eq!(cap("ask <@1>. he knows"), "Ask <@1>. He knows");
        assert_eq!(
            cap("look:\n```\na. b\n```\nand"),
            "Look:\n```\na. b\n```\nand"
        );
    }

    #[test]
    fn words_with_capitals_or_digits_stay() {
        same(&["iPhone is good", "x2 is good", "eBay. macOS"]);
        assert_eq!(cap("iPhone is good. really"), "iPhone is good. Really");
    }

    #[test]
    fn continuations_abbreviations_and_numbers_go_on() {
        same(&[
            "...and then",
            "…and then",
            "Well... maybe",
            "Well… maybe",
            "Fruit, e.g. apples",
            "Т.е. вот так, т. е. вот так и т.д. и т.п. вот",
            "Owoce, np. jabłka, m.in. gruszki",
            "Fruta, p. ej. manzanas",
            "Elma vb. meyveler",
            "At 5 p.m. we go",
            "1. apples 2. pears",
            "1. apples\n2. pears",
            "\"What?\" he asked",
            "«Что?» спросил он",
            "— Что? — спросил он",
            "It works (finally!) and well",
            "Apples, pears, etc., and more",
        ]);
    }

    #[test]
    fn new_lines_the_skip_list_and_turkish_follow_the_options() {
        assert_eq!(cap("one\ntwo"), "One\ntwo");
        let lines = Options {
            every_line: true,
            ..Options::default()
        };
        assert_eq!(capitalize("one\ntwo\n- three", &lines), "One\nTwo\n- Three");
        assert_eq!(capitalize("1. one\n2. two", &lines), "1. one\n2. two");
        let skip = Options {
            skip: ["lol".to_string(), "ок".to_string()].into(),
            ..Options::default()
        };
        assert_eq!(capitalize("lol, yes. ок! no", &skip), "lol, yes. ок! No");
        let turkish = Options {
            turkish: true,
            ..Options::default()
        };
        assert_eq!(capitalize("iyi. ılık. şu", &turkish), "İyi. Ilık. Şu");
        assert_eq!(cap("iyi"), "Iyi");
    }

    #[test]
    fn sent_and_edited_messages_are_changed_and_nothing_else() {
        let plugin = WriteUppercase::new();
        let run = |method, route, body: &str| {
            let mut host = Cfg::default().with(
                SKIP_WORDS,
                Val::List(vec![Val::Str(" LOL ".into()), Val::Str(String::new())]),
            );
            let mut body = j(body);
            let event = Event::RestRequest {
                method,
                route,
                body: Some(&mut body),
            };
            let verdict = plugin.on_event(&mut host, event);
            (
                matches!(verdict, Verdict::Changed),
                body.str_at(&["content"]).map(str::to_string),
            )
        };
        let hi = r#"{"content":"hi"}"#;
        let changed = (true, Some("Hi".to_string()));
        assert_eq!(run("POST", "/channels/1/messages", hi), changed);
        assert_eq!(run("PATCH", "/channels/1/messages/2", hi), changed);
        assert!(!run("POST", "/channels/1/messages", r#"{"content":"lol"}"#).0);
        assert!(!run("POST", "/channels/1/messages", "{}").0);
        assert!(!run("POST", "/channels/1/threads", hi).0);
    }

    #[test]
    fn the_language_decides_the_turkish_letter() {
        let mut host = Rec::default();
        assert!(!Options::read(&host).turkish);
        host.lang = "tr";
        assert!(Options::read(&host).turkish);
    }

    /// TextReplace goes first, so what its rules write starts with a capital too.
    #[test]
    fn it_runs_after_the_plugins_that_rewrite_the_text() {
        let plugins = crate::builtin();
        let at = |id: &str| {
            plugins
                .iter()
                .position(|p| p.manifest().id == id)
                .unwrap_or_else(|| panic!("{id}"))
        };
        for id in ["text_replace", "normalize_message_links", "send_timestamps"] {
            assert!(at(id) < at(PLUGIN_ID), "{id}");
        }
    }
}
