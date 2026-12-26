//! A message with files: `multipart/form-data`, whose `payload_json` part is the message as a
//! plain send has it. Only the bytes of that part are ever replaced; the files, their names and
//! every other byte of the form stay as they came.

use memchr::memmem;
use phoecord_core::Val;
use std::ops::Range;

/// RFC 2046 allows no longer one.
const MAX_BOUNDARY: usize = 70;

pub struct Form {
    /// The `payload_json` part.
    pub payload: Val,
    /// Where it lies in the body.
    at: Range<usize>,
}

impl Form {
    /// `None`: not a form, or not one that is understood to its last part.
    pub fn read(content_type: &str, body: &[u8]) -> Option<Form> {
        let next = format!("\r\n--{}", boundary(content_type)?);
        let next = memmem::Finder::new(&next);
        // The first delimiter has no line break of its own in front.
        let mut rest = next.needle().len() - 2;
        if !body.starts_with(&next.needle()[2..]) {
            return None;
        }
        let mut found = None;
        while !body.get(rest..)?.starts_with(b"--") {
            if !body[rest..].starts_with(b"\r\n") {
                return None;
            }
            let head = rest + 2;
            let end = rest + next.find(&body[rest..])?;
            // From the line break in front: a part may have no headers.
            let data = rest + memmem::find(&body[rest..end], b"\r\n\r\n")? + 4;
            if is_payload(body.get(head..data)?)? {
                if found.is_some() {
                    return None;
                }
                found = Some(data..end);
            }
            rest = end + next.needle().len();
        }
        let at = found?;
        let payload = serde_json::from_slice(&body[at.clone()]).ok()?;
        Some(Form {
            payload: Val::from_json(payload),
            at,
        })
    }

    /// `body`, which this form was read from, with `payload` in the place of the one it has.
    pub fn with(&self, body: &[u8], payload: &[u8]) -> Vec<u8> {
        [&body[..self.at.start], payload, &body[self.at.end..]].concat()
    }
}

fn boundary(content_type: &str) -> Option<&str> {
    let (kind, parameters) = content_type.split_once(';')?;
    if !kind.trim().eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    let mut parameters = parameters
        .split(';')
        .filter_map(|p| p.trim().split_once('='));
    let (_, value) = parameters.find(|(name, _)| name.trim().eq_ignore_ascii_case("boundary"))?;
    let value = value.trim().trim_matches('"');
    (1..=MAX_BOUNDARY).contains(&value.len()).then_some(value)
}

/// Whether these headers are those of `payload_json`. `None`: they are, and say more about its
/// bytes than may be said of others in their place.
fn is_payload(headers: &[u8]) -> Option<bool> {
    let headers = String::from_utf8_lossy(headers).to_ascii_lowercase();
    let line = |name: &str| {
        let mut lines = headers.split("\r\n").filter_map(|l| l.split_once(':'));
        lines.find(|(n, _)| n.trim() == name).map(|(_, v)| v.trim())
    };
    let named = line("content-disposition").is_some_and(|v| {
        v.split(';')
            .any(|p| matches!(p.trim(), "name=\"payload_json\"" | "name=payload_json"))
    });
    let plain = line("content-length").is_none() && line("content-transfer-encoding").is_none();
    (!named || plain).then_some(named)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE: &str = "multipart/form-data; boundary=B";
    const FILE: &[u8] = b"\x89PNG\r\n\x1a\n\x00\xff\r\n--A\r\n\r\n --B\r\nname=\"payload_json\"";

    fn form(payload: &str) -> Vec<u8> {
        let head = b"--B\r\ncontent-disposition: form-data; name=\"files[0]\"; filename=\"a;b.png\"\r\nX: \xff\r\n\r\n";
        let middle = format!(
            "\r\n--B\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{payload}\r\n--B--\r\nepilogue"
        );
        [&head[..], FILE, middle.as_bytes()].concat()
    }

    #[test]
    fn only_the_payload_is_replaced() {
        let body = form(r#"{"content":"a"}"#);
        for kind in [TYPE, "Multipart/Form-Data; charset=x; Boundary=\"B\""] {
            let read = Form::read(kind, &body).unwrap();
            assert_eq!(read.payload.str_at(&["content"]), Some("a"));
            assert_eq!(read.with(&body, br#"{"b":1}"#), form(r#"{"b":1}"#));
        }
    }

    #[test]
    fn what_is_not_understood_is_no_form() {
        let good =
            "--B\r\nContent-Disposition: form-data; name=\"payload_json\"\r\n\r\n{}\r\n--B--";
        assert!(Form::read(TYPE, good.as_bytes()).is_some());
        for kind in [
            "application/json",
            "multipart/form-data",
            "multipart/form-data; boundary=",
            "multipart/form-data; boundary=C",
        ] {
            assert!(Form::read(kind, good.as_bytes()).is_none(), "{kind}");
        }
        let part = &good[..good.len() - 5];
        for (what, body) in [
            ("a preamble", format!("x\r\n{good}")),
            ("two payloads", format!("{part}{good}")),
            ("no payload", good.replace("payload_json", "files[0]")),
            ("no JSON", good.replace("{}", "{")),
            ("a longer boundary", good.replace("--B\r\n", "--BB\r\n")),
            (
                "a length of its own",
                good.replace("\r\n\r\n", "\r\nContent-Length: 2\r\n\r\n"),
            ),
        ] {
            assert!(Form::read(TYPE, body.as_bytes()).is_none(), "{what}");
        }
        for cut in 0..good.len() {
            assert!(Form::read(TYPE, &good.as_bytes()[..cut]).is_none(), "{cut}");
        }
    }
}
