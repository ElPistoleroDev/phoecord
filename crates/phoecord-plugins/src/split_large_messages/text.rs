//! Cutting a long text into messages.
//!
//! A cut goes to the end of a paragraph, else of a line, else to a space, else between two
//! characters, and never inside a mention, an emoji, a link or a time stamp, nor inside one
//! visible character (an emoji of several code points). A code block that goes on in the next
//! message is closed and opened again with its language, a quote is started again, and a text
//! that is one spoiler becomes one spoiler per message.

use regex::Regex;
use std::sync::LazyLock;

const FENCE: &str = "```";
const SPOILER: &str = "||";
/// Everything after it is a quote.
const LONG_QUOTE: &str = ">>> ";
const QUOTE: &str = "> ";

/// What Discord reads as one thing: mentions, channels, emoji, commands and time stamps in angle
/// brackets, masked links, plain links.
static WHOLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        <(?: @[!&]?\d+ | \#\d+ | a?:\w+:\d+ | t:-?\d+(?::\w)? | id:\w+ | /[^<>\n]{1,100}:\d+ )>
        | \[[^\[\]\n]+\]\(<?https?://[^\s()<>]+>?(?:\s[^\n()]*)?\)
        | <https?://[^\s<>]+>
        | https?://[^\s<>|]+
        ",
    )
    .expect("a constant pattern")
});

/// The length Discord's limit counts, in UTF-16 units.
pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// One closed code block: where its opening fence starts, where the code does (after the
/// language's line), where the code ends (its last character that is no white space) and where
/// the closing fence ends.
struct Block {
    open: usize,
    code: usize,
    code_end: usize,
    close: usize,
    lang: String,
}

fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find(FENCE).map(|i| from + i) {
        let inner = open + FENCE.len();
        let Some(end) = text[inner..].find(FENCE).map(|i| inner + i) else {
            break;
        };
        let is_lang = |s: &str| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_+-.#".contains(&b))
        };
        let (lang, code) = match text[inner..end].split_once('\n') {
            Some((line, _)) if is_lang(line) => (line.to_owned(), inner + line.len() + 1),
            _ => (String::new(), inner),
        };
        let code = code + (text[code..end].len() - text[code..end].trim_start_matches('\n').len());
        out.push(Block {
            open,
            code,
            code_end: code + text[code..end].trim_end().len(),
            close: end + FENCE.len(),
            lang,
        });
        from = end + FENCE.len();
    }
    out
}

/// Whether `c` belongs to the character before it: joiners, variation selectors, skin tones,
/// combining marks, the tags of flags.
fn joins(c: char) -> bool {
    matches!(c,
        '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{300}'..='\u{36f}'
        | '\u{20d0}'..='\u{20ff}' | '\u{e0020}'..='\u{e007f}')
}

fn is_flag(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

/// How good a place for a cut is, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Paragraph,
    Line,
    Space,
    Char,
}

const KINDS: usize = 4;

/// The text with what the cuts need to know of it.
struct Source<'a> {
    text: &'a str,
    blocks: Vec<Block>,
    whole: Vec<std::ops::Range<usize>>,
    limit: usize,
}

impl Source<'_> {
    /// The code block that is open at `at`: a cut there closes it.
    fn block(&self, at: usize) -> Option<&Block> {
        self.blocks.iter().find(|b| b.code < at && at < b.close)
    }

    /// The start of the line `at` is in.
    fn line(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |i| i + 1)
    }

    fn in_code(&self, at: usize) -> bool {
        self.blocks.iter().any(|b| b.open <= at && at < b.close)
    }

    /// The quote mark a message that starts at `at` needs to go on with the quote.
    fn quote(&self, at: usize) -> &'static str {
        let mut line = 0;
        for l in self.text[..at].split_inclusive('\n') {
            if l.starts_with(LONG_QUOTE) && !self.in_code(line) {
                return LONG_QUOTE;
            }
            line += l.len();
        }
        let line = self.line(at);
        if line < at && self.text[line..at].starts_with(QUOTE) && !self.in_code(line) {
            QUOTE
        } else {
            ""
        }
    }

    /// What a message that starts at `at` begins with.
    fn head(&self, at: usize) -> String {
        if at == 0 {
            return String::new();
        }
        let quote = self.quote(at);
        match self.block(at) {
            Some(b) => format!("{quote}{FENCE}{}\n", b.lang),
            None => quote.to_owned(),
        }
    }

    /// What a message that ends at `at` closes with.
    fn tail(&self, at: usize) -> &'static str {
        match self.block(at) {
            Some(_) => "\n```",
            None => "",
        }
    }

    /// Whether the text may be cut at `at` (a character's start) at all. `long`: inside a link or
    /// a mention too, when one alone is longer than a message.
    fn cuttable(&self, at: usize, long: bool) -> bool {
        // Not in a block's fences or language, nor where a part of it would hold no code.
        if self.blocks.iter().any(|b| {
            (b.open < at && at <= b.code) || (b.code_end <= at && at < b.close && b.code < at)
        }) {
            return false;
        }
        if !long && self.whole.iter().any(|r| r.start < at && at < r.end) {
            return false;
        }
        let mut before = self.text[..at].chars().rev();
        let (Some(last), Some(next)) = (before.next(), self.text[at..].chars().next()) else {
            return false;
        };
        if joins(next) || last == '\u{200d}' {
            return false;
        }
        // A flag is two letters.
        let flags = std::iter::once(last)
            .chain(before)
            .take_while(|c| is_flag(*c));
        !(is_flag(next) && flags.count() % 2 == 1)
    }

    fn kind(&self, at: usize) -> Kind {
        let before = &self.text[..at];
        if before.ends_with("\n\n") && self.block(at).is_none() {
            Kind::Paragraph
        } else if before.ends_with('\n') || self.blocks.iter().any(|b| b.close == at) {
            Kind::Line
        } else if before.ends_with([' ', '\t']) {
            Kind::Space
        } else {
            Kind::Char
        }
    }

    /// Where the message that starts at `from` ends; `None` when not one character fits.
    fn cut(&self, from: usize, long: bool) -> Option<usize> {
        let head = units(&self.head(from));
        let mut best = [None; KINDS];
        let mut late = [None; KINDS];
        // The units so far, and those of the white space at the end, which is not sent.
        let (mut used, mut blank) = (head, 0);
        for (i, c) in self.text[from..].char_indices() {
            let at = from + i;
            if at > from && self.cuttable(at, long) {
                let spare = if self.block(at).is_none() {
                    blank
                } else {
                    usize::from(self.text[..at].ends_with('\n'))
                };
                if used - spare + units(self.tail(at)) <= self.limit {
                    let kind = self.kind(at) as usize;
                    best[kind] = Some(at);
                    if used - head >= self.limit.saturating_sub(head) / 2 {
                        late[kind] = Some(at);
                    }
                }
            }
            used += c.len_utf16();
            blank = if c.is_whitespace() {
                blank + c.len_utf16()
            } else {
                0
            };
            if used - blank > self.limit {
                break;
            }
        }
        // A good place in the second half of the message, else any good place, else a character.
        late[..Kind::Char as usize]
            .iter()
            .chain(&best)
            .find_map(|at| *at)
    }

    /// The message of `from..to`.
    fn part(&self, from: usize, to: usize) -> String {
        let mut body = &self.text[from..to];
        if self.block(to).is_some() {
            body = body
                .strip_suffix('\n')
                .unwrap_or_else(|| body.trim_end_matches(' '));
        }
        if self.block(from).is_none() {
            body = body.trim_start();
        }
        if self.block(to).is_none() {
            body = body.trim_end();
        }
        if body.is_empty() {
            return String::new();
        }
        format!("{}{body}{}", self.head(from), self.tail(to))
    }
}

/// `text` as messages of at most `limit` UTF-16 units each, in order; `None` when it needs more
/// than `max` of them. A text within the limit is one message, as it is.
pub fn split(text: &str, limit: usize, max: usize) -> Option<Vec<String>> {
    if units(text) <= limit {
        return Some(vec![text.to_owned()]);
    }
    // One spoiler over everything: one over each message.
    let trimmed = text.trim();
    if let Some(inner) = trimmed
        .strip_prefix(SPOILER)
        .and_then(|t| t.strip_suffix(SPOILER))
        && !inner.contains(SPOILER)
        && limit > 2 * SPOILER.len()
    {
        let parts = split(inner, limit - 2 * SPOILER.len(), max)?;
        return Some(
            parts
                .into_iter()
                .map(|p| format!("{SPOILER}{p}{SPOILER}"))
                .collect(),
        );
    }
    let blocks = blocks(text);
    let source = Source {
        text,
        whole: WHOLE
            .find_iter(text)
            .map(|m| m.range())
            .filter(|r| {
                !blocks
                    .iter()
                    .any(|b| b.open <= r.start && r.start < b.close)
            })
            .collect(),
        blocks,
        limit,
    };
    let mut parts = Vec::new();
    let mut from = 0;
    while from < text.len() {
        let rest = source.part(from, text.len());
        let to = if units(&rest) <= limit {
            text.len()
        } else {
            source.cut(from, false).or_else(|| source.cut(from, true))?
        };
        let part = source.part(from, to);
        if !part.is_empty() {
            if parts.len() == max {
                return None;
            }
            parts.push(part);
        }
        from = to;
    }
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(text: &str, limit: usize) -> Vec<String> {
        let parts = split(text, limit, 1000).expect("fits in 1000");
        for p in &parts {
            assert!(units(p) <= limit, "{} > {limit}: {p:?}", units(p));
            assert!(!p.trim().is_empty());
        }
        parts
    }

    #[test]
    fn a_short_text_is_one_message_as_it_is() {
        assert_eq!(cut("  hi \n", 10), ["  hi \n"]);
        assert_eq!(split("", 10, 5), Some(vec![String::new()]));
    }

    #[test]
    fn paragraphs_come_before_lines_before_spaces_before_characters() {
        assert_eq!(cut("aaaa bb\n\ncc\ndddd", 14), ["aaaa bb", "cc\ndddd"]);
        assert_eq!(cut("aaaa bb\ncc dddd", 12), ["aaaa bb", "cc dddd"]);
        assert_eq!(cut("aaaa bbbb cccc", 11), ["aaaa bbbb", "cccc"]);
        assert_eq!(cut("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        // A paragraph's end near the start is not worth a message of its own.
        assert_eq!(cut("a\n\nbbbb cccc dddd", 14), ["a\n\nbbbb cccc", "dddd"]);
    }

    #[test]
    fn nothing_but_white_space_is_lost() {
        let text =
            "Lorem ipsum dolor sit amet, consectetur 😀 adipiscing elit.\nSed do eiusmod\n\n\
                    tempor incididunt ut labore et dolore magna aliqua "
                .repeat(20);
        for limit in [7, 20, 50, 333] {
            let squeeze = |s: &str| s.split_whitespace().collect::<String>();
            assert_eq!(squeeze(&cut(&text, limit).concat()), squeeze(&text));
        }
    }

    #[test]
    fn mentions_emoji_links_and_time_stamps_stay_whole() {
        for whole in [
            "<@123456789012345678>",
            "<@!123456789012345678>",
            "<@&123456789012345678>",
            "<#123456789012345678>",
            "<a:wave:123456789012345678>",
            "<t:1700000000:R>",
            "</play song:123456789012345678>",
            "https://example.com/a/very/long/path?x=1",
            "[a link](https://example.com/a)",
        ] {
            for pad in 0..40 {
                let text = format!("{}{whole}{}", "x".repeat(pad), "y".repeat(30));
                let parts = cut(&text, 45);
                assert!(parts.iter().any(|p| p.contains(whole)), "{pad}: {parts:?}");
            }
        }
        // One longer than a message has to be cut.
        let long = format!("https://e.com/{}", "a".repeat(50));
        assert_eq!(cut(&long, 20).concat(), long);
    }

    #[test]
    fn a_visible_character_stays_whole() {
        // A family (8 units), a flag (4), a skin tone (4), an accent (2).
        for whole in ["👨\u{200d}👩\u{200d}👧", "🇵🇱", "👍🏽", "e\u{301}"] {
            for pad in 0..9 {
                let text = format!("{}{}", "x".repeat(pad), whole.repeat(6));
                for part in cut(&text, 9) {
                    let rest = part.trim_start_matches('x').replace(whole, "");
                    assert_eq!(rest, "", "{pad} {whole}: {part:?}");
                }
            }
        }
    }

    #[test]
    fn a_code_block_is_closed_and_opened_again_with_its_language() {
        let text = "look:\n```rust\nfn a() {\n    b();\n}\n\nfn c() {}\n```\nthat is all";
        let parts = cut(text, 35);
        assert_eq!(
            parts,
            [
                "look:\n```rust\nfn a() {\n    b();\n```",
                "```rust\n}\n\nfn c() {}\n```",
                "that is all"
            ]
            .map(str::to_owned)
        );
        for limit in 20..80 {
            for p in cut(text, limit) {
                assert_eq!(p.matches(FENCE).count() % 2, 0, "{limit}: {p:?}");
                assert!(!p.contains("```rust\n```"), "{limit}: {p:?}");
                assert!(!p.contains("```rust\n\n```"), "{limit}: {p:?}");
            }
        }
        // Indentation is kept where the code goes on.
        let deep = format!("```\n{}```", "    x = 1\n".repeat(10));
        for p in cut(&deep, 30) {
            for line in p.lines().filter(|l| l.contains('x')) {
                assert_eq!(line, "    x = 1");
            }
        }
        // No language, and a fence that never closes.
        assert_eq!(cut("```aa bb cc```", 12), ["```aa\n```", "```\nbb cc```"]);
        assert_eq!(cut("```aaa bbb", 7), ["```aaa", "bbb"]);
    }

    #[test]
    fn quotes_and_a_whole_spoiler_go_on() {
        assert_eq!(cut("a\n> bbb ccc", 8), ["a\n> bbb", "> ccc"]);
        assert_eq!(cut("> bbb\nccc", 6), ["> bbb", "ccc"]);
        assert_eq!(cut(">>> aaa\nbbb\nccc", 11), [">>> aaa\nbbb", ">>> ccc"]);
        assert_eq!(cut("||aaa bbb||", 8), ["||aaa||", "||bbb||"]);
        // Two spoilers are not one.
        assert_eq!(cut("||a|| b ||c||", 8), ["||a|| b", "||c||"]);
    }

    #[test]
    fn more_than_the_most_messages_is_refused() {
        assert_eq!(split(&"a".repeat(30), 10, 3).map(|p| p.len()), Some(3));
        assert_eq!(split(&"a".repeat(31), 10, 3), None);
    }
}
