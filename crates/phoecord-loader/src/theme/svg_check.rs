//! Whether an SVG of an icon pack ([`super::icon_packs`]) may be handed to the client.
//!
//! The file is someone else's, and the client's SVG renderer follows links to files, takes entities
//! and repeats what a mask or a `use` names. An icon needs none of that, so what is allowed is a
//! list: shapes, groups, gradients and plain clips. Anything else, and anything that does not read
//! as XML, and the icon is refused; the client's own is drawn then.

/// The longest SVG taken, in bytes.
pub const MAX_SVG: usize = 64 * 1024;
const MAX_ELEMENTS: usize = 2000;
const MAX_DEPTH: usize = 32;

const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "defs",
    "clippath",
    "mask",
    "lineargradient",
    "radialgradient",
    "stop",
    "title",
    "desc",
];

/// Why an SVG is refused, in English: it goes to the log and to `phoecord theme icons`.
pub fn check(bytes: &[u8]) -> Result<(), &'static str> {
    if bytes.len() > MAX_SVG {
        return Err("larger than 64 KB");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "not UTF-8 text")?;
    let mut rest = text.trim_start_matches('\u{feff}');
    let mut open: Vec<String> = Vec::new();
    let (mut elements, mut closed) = (0, false);
    while let Some(at) = rest.find('<') {
        if rest[..at].contains('&') {
            return Err("an entity");
        }
        if open.is_empty() && !rest[..at].trim().is_empty() {
            return Err("text outside of <svg>");
        }
        rest = &rest[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = &comment[comment.find("-->").ok_or("an open comment")? + 3..];
            continue;
        }
        if let Some(prolog) = rest.strip_prefix("<?xml ") {
            rest = &prolog[prolog.find("?>").ok_or("an open declaration")? + 2..];
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            return Err("a declaration such as DOCTYPE");
        }
        let end = tag_end(rest).ok_or("an open tag")?;
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            if open.pop().as_deref() != Some(name.trim()) {
                return Err("tags that do not match");
            }
            closed = open.is_empty();
            continue;
        }
        if closed {
            return Err("more than one root");
        }
        elements += 1;
        if elements > MAX_ELEMENTS {
            return Err("too many elements");
        }
        let (tag, empty) = match tag.strip_suffix('/') {
            Some(tag) => (tag, true),
            None => (tag, false),
        };
        let name = tag.split_ascii_whitespace().next().unwrap_or_default();
        let kind = name.to_ascii_lowercase();
        if open.is_empty() != (kind == "svg") {
            return Err("<svg> is not the root");
        }
        if !ELEMENTS.contains(&kind.as_str()) {
            return Err("an element other than shapes, gradients and clips");
        }
        let clip = |name: &str| matches!(name.to_ascii_lowercase().as_str(), "clippath" | "mask");
        // What a clip draws may not be clipped in its turn: each step would double the work.
        attributes(
            &tag[name.len()..],
            clip(name) || open.iter().any(|n| clip(n)),
        )?;
        if empty {
            closed = open.is_empty();
        } else {
            open.push(name.to_owned());
            if open.len() > MAX_DEPTH {
                return Err("elements nested too deep");
            }
        }
    }
    match closed && rest.trim().is_empty() {
        true => Ok(()),
        false => Err("not an SVG"),
    }
}

/// Where the tag `text` opens with ends: its `>` outside of quotes.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(at),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            _ => {}
        }
    }
    None
}

fn attributes(mut rest: &str, in_clip: bool) -> Result<(), &'static str> {
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Ok(());
        }
        let (name, after) = rest.split_once('=').ok_or("an attribute without a value")?;
        let name = name.trim().to_ascii_lowercase();
        let after = after.trim_start();
        let quote = after
            .chars()
            .next()
            .filter(|c| matches!(c, '"' | '\''))
            .ok_or("an attribute without quotes")?;
        let (value, next) = after[1..].split_once(quote).ok_or("an open attribute")?;
        rest = next;
        if value.contains(['&', '<', '\\']) {
            return Err("an entity or an escape in an attribute");
        }
        if name.starts_with("on") {
            return Err("a script");
        }
        let local = name.rsplit(':').next().unwrap_or_default();
        if matches!(local, "href" | "src" | "base") && !value.trim_start().starts_with('#') {
            return Err("a link to something outside");
        }
        if name.starts_with("xmlns") {
            continue;
        }
        let value = value.to_ascii_lowercase();
        if value.contains("@import") || value.contains("/*") {
            return Err("CSS other than plain properties");
        }
        for (at, _) in value.match_indices("url(") {
            let inside = value[at + 4..].trim_start_matches([' ', '"', '\'']);
            if !inside.starts_with('#') {
                return Err("a link to something outside");
            }
            if in_clip {
                return Err("a clip inside a clip");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(inside: &str) -> String {
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\">{inside}</svg>")
    }

    #[test]
    fn icons_as_packs_have_them_pass() {
        for inside in [
            "<path fill=\"currentColor\" d=\"M0 0h24v24z\"/>",
            "<g fill='none'><title>A > b</title><circle cx=\"1\" cy=\"1\" r=\"1\"></circle></g>",
            "<defs><clipPath id=\"a\"><path d=\"M0 0\"/></clipPath></defs><g clip-path=\"url(#a)\"/>",
            "<!-- made by <hand> --><rect width=\"1\" height=\"1\" style=\"fill:url(#g)\"/>",
        ] {
            assert_eq!(check(svg(inside).as_bytes()), Ok(()), "{inside}");
        }
        let whole = format!("\u{feff}<?xml version=\"1.0\"?>\n{}\n", svg(""));
        assert_eq!(check(whole.as_bytes()), Ok(()));
    }

    #[test]
    fn what_reaches_out_or_repeats_is_refused() {
        for inside in [
            "<image href=\"file:///c:/x.png\"/>",
            "<use href=\"#a\"/>",
            "<script>1</script>",
            "<style>@import url(x)</style>",
            "<foreignObject/>",
            "<path onload=\"x()\"/>",
            "<path fill=\"url(http://a/b#c)\"/>",
            "<path style=\"fill:URL( 'x.svg#a')\"/>",
            "<linearGradient xlink:href=\"x.svg#a\"/>",
            "<path d=\"&a;\"/>",
            "<title>&a;</title>",
            "<mask id=\"a\"><path mask=\"url(#b)\"/></mask>",
            "<clipPath id=\"a\" clip-path=\"url(#b)\"/>",
            "<path style=\"fill:u\\72l(x)\"/>",
            "<g>",
            "</g>",
            "<path d=M0/>",
            "<path d=\"M0/>",
        ] {
            assert!(check(svg(inside).as_bytes()).is_err(), "{inside}");
        }
        for whole in [
            "",
            "hello",
            "<path d=\"M0\"/>",
            "<!DOCTYPE svg [<!ENTITY a \"b\">]><svg/>",
            "<svg/><svg/>",
            "<svg/>tail",
            "<svg",
        ] {
            assert!(check(whole.as_bytes()).is_err(), "{whole}");
        }
        assert!(check(b"\xff\xfe<svg/>").is_err());
        assert!(check(svg(&"<g>".repeat(40)).as_bytes()).is_err());
        assert!(check(svg(&"<g/>".repeat(3000)).as_bytes()).is_err());
        assert!(check(&vec![b' '; MAX_SVG + 1]).is_err());
    }
}
