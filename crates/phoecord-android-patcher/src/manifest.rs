//! What an APK says about itself in its binary `AndroidManifest.xml`: the attributes of the root
//! element, read as Android reads them. The file is not trusted: every place in it is checked.

use anyhow::{Context, bail, ensure};

const XML: u16 = 0x0003;
const STRINGS: u16 = 0x0001;
const RESOURCES: u16 = 0x0180;
const ELEMENT: u16 = 0x0102;
/// "No string" and "no namespace".
const NONE: u32 = u32::MAX;
const UTF8: u32 = 1 << 8;
/// The kinds of value an attribute may have.
const TEXT: u8 = 0x03;
const DECIMAL: u8 = 0x10;
const HEX: u8 = 0x11;

// Android knows its own attributes by these numbers, whatever their names in the file are.
const VERSION_CODE: u32 = 0x0101_021B;
const VERSION_NAME: u32 = 0x0101_021C;
const VERSION_CODE_MAJOR: u32 = 0x0101_0576;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub package: String,
    /// The split's name, such as `config.arm64_v8a`; none in `base.apk`.
    pub split: Option<String>,
    pub version_code: u64,
    /// Splits often have none.
    pub version_name: Option<String>,
}

fn u16_at(bytes: &[u8], at: usize) -> anyhow::Result<u16> {
    let end = at.checked_add(2).context("cut short")?;
    let part = bytes.get(at..end).context("cut short")?;
    Ok(u16::from_le_bytes(part.try_into()?))
}

fn u32_at(bytes: &[u8], at: usize) -> anyhow::Result<u32> {
    let end = at.checked_add(4).context("cut short")?;
    let part = bytes.get(at..end).context("cut short")?;
    Ok(u32::from_le_bytes(part.try_into()?))
}

/// One piece of the file: its kind, how long its header is, and all of it.
struct Chunk<'a> {
    kind: u16,
    header: usize,
    bytes: &'a [u8],
}

fn chunk(bytes: &[u8]) -> anyhow::Result<Chunk<'_>> {
    let header = usize::from(u16_at(bytes, 2)?);
    let size = u32_at(bytes, 4)? as usize;
    ensure!((8..=size).contains(&header), "a part with a wrong size");
    Ok(Chunk {
        kind: u16_at(bytes, 0)?,
        header,
        bytes: bytes.get(..size).context("cut short")?,
    })
}

pub fn read(bytes: &[u8]) -> anyhow::Result<Manifest> {
    let xml = chunk(bytes)?;
    ensure!(xml.kind == XML, "not a binary manifest");
    let (mut strings, mut resources) = (None, None);
    let mut rest = &xml.bytes[xml.header..];
    while !rest.is_empty() {
        let part = chunk(rest)?;
        rest = &rest[part.bytes.len()..];
        match part.kind {
            STRINGS if strings.is_none() => strings = Some(part),
            RESOURCES if resources.is_none() => resources = Some(part),
            // Only the first one: the root.
            ELEMENT => {
                let strings = strings.context("no names")?;
                return root(&strings, resources.as_ref(), &part);
            }
            _ => {}
        }
    }
    bail!("no element")
}

fn root(
    strings: &Chunk<'_>,
    resources: Option<&Chunk<'_>>,
    element: &Chunk<'_>,
) -> anyhow::Result<Manifest> {
    let bytes = &element.bytes[element.header..];
    let name = string(strings, u32_at(bytes, 4)?)?;
    ensure!(name == "manifest", "its root is not a manifest");
    let start = usize::from(u16_at(bytes, 8)?);
    let size = usize::from(u16_at(bytes, 10)?);
    let count = usize::from(u16_at(bytes, 12)?);
    ensure!(size >= 20, "its attributes are too short");

    let (mut package, mut split) = (None, None);
    let (mut code, mut major, mut version_name) = (None, None, None);
    for index in 0..count {
        let attribute = bytes
            .get(start + index * size..)
            .context("an attribute is cut short")?;
        let (space, name) = (u32_at(attribute, 0)?, u32_at(attribute, 4)?);
        let kind = *attribute.get(15).context("an attribute is cut short")?;
        let data = u32_at(attribute, 16)?;
        let text = || {
            ensure!(kind == TEXT, "an attribute is not a text");
            string(strings, data)
        };
        let number = || {
            ensure!(matches!(kind, DECIMAL | HEX), "a version is not a number");
            Ok(u64::from(data))
        };
        let known = resources
            .and_then(|r| u32_at(r.bytes, r.header.checked_add(name as usize * 4)?).ok())
            .unwrap_or(0);
        match known {
            VERSION_CODE => once(&mut code, number()?)?,
            VERSION_CODE_MAJOR => once(&mut major, number()?)?,
            // It may also point into the resources; then it is not told.
            VERSION_NAME if kind == TEXT => once(&mut version_name, text()?)?,
            0 if space == NONE => match &*string(strings, name)? {
                "package" => once(&mut package, text()?)?,
                "split" => once(&mut split, text()?)?,
                _ => {}
            },
            _ => {}
        }
    }
    Ok(Manifest {
        package: package.context("it names no package")?,
        split: split.filter(|name| !name.is_empty()),
        version_code: major.unwrap_or(0) << 32 | code.context("it names no version")?,
        version_name,
    })
}

/// Two of one attribute could be read in two ways.
fn once<T>(place: &mut Option<T>, value: T) -> anyhow::Result<()> {
    ensure!(place.is_none(), "an attribute is there twice");
    *place = Some(value);
    Ok(())
}

fn string(pool: &Chunk<'_>, index: u32) -> anyhow::Result<String> {
    let (count, flags) = (u32_at(pool.bytes, 8)?, u32_at(pool.bytes, 16)?);
    ensure!(index < count, "a text that is not there");
    let offset = u32_at(pool.bytes, pool.header + index as usize * 4)? as usize;
    let start = (u32_at(pool.bytes, 20)? as usize)
        .checked_add(offset)
        .context("cut short")?;
    let bytes = pool.bytes.get(start..).context("cut short")?;
    if flags & UTF8 != 0 {
        // Its length in characters, then in bytes; each in one byte, or in two with the top bit.
        let length = |bytes: &[u8]| -> anyhow::Result<(usize, usize)> {
            let first = usize::from(*bytes.first().context("cut short")?);
            if first & 0x80 == 0 {
                return Ok((first, 1));
            }
            let second = usize::from(*bytes.get(1).context("cut short")?);
            Ok(((first & 0x7F) << 8 | second, 2))
        };
        let (_, skip) = length(bytes)?;
        let (size, more) = length(&bytes[skip..])?;
        let text = bytes[skip + more..].get(..size).context("cut short")?;
        return Ok(std::str::from_utf8(text)?.to_owned());
    }
    let first = usize::from(u16_at(bytes, 0)?);
    let (size, skip) = if first & 0x8000 == 0 {
        (first, 2)
    } else {
        ((first & 0x7FFF) << 16 | usize::from(u16_at(bytes, 2)?), 4)
    };
    let text = bytes[skip..].get(..size * 2).context("cut short")?;
    let units: Vec<u16> = text
        .as_chunks()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    Ok(String::from_utf16(&units)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    fn sample() -> Manifest {
        Manifest {
            package: "com.discord".into(),
            split: Some("config.arm64_v8a".into()),
            version_code: 359_024,
            version_name: Some("359.24 - Stable".into()),
        }
    }

    #[test]
    fn reads_what_the_root_says() {
        let mut manifest = sample();
        assert_eq!(read(&fixtures::manifest(&manifest)).unwrap(), manifest);
        manifest.split = None;
        manifest.version_name = None;
        manifest.version_code = 5 << 32 | 7;
        assert_eq!(read(&fixtures::manifest(&manifest)).unwrap(), manifest);
    }

    #[test]
    fn reads_the_other_way_to_write_texts() {
        // A pool in UTF-8 with one short text and one longer than 127 bytes.
        let long = "x".repeat(300);
        let mut texts = b"\x02\x02hi\0".to_vec();
        let second = texts.len() as u32;
        texts.extend([0x81, 0x2C, 0x81, 0x2C]);
        texts.extend(long.as_bytes());
        let mut pool = Vec::new();
        pool.extend([1u16, 28].iter().flat_map(|v| v.to_le_bytes()));
        let size = 28 + 8 + texts.len() as u32;
        for word in [size, 2, 0, UTF8, 36, 0, 0, second] {
            pool.extend(word.to_le_bytes());
        }
        pool.extend(texts);
        let pool = chunk(&pool).unwrap();
        assert_eq!(string(&pool, 0).unwrap(), "hi");
        assert_eq!(string(&pool, 1).unwrap(), long);
        assert!(string(&pool, 2).is_err());
    }

    #[test]
    fn a_damaged_one_does_not_panic() {
        let whole = fixtures::manifest(&sample());
        for length in 0..whole.len() {
            let _ = read(&whole[..length]);
        }
        for at in 0..whole.len() {
            for bad in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut bytes = whole.clone();
                bytes[at] = bad;
                let _ = read(&bytes);
            }
        }
        assert!(read(b"<manifest package='com.discord'/>").is_err());
    }

    #[test]
    fn the_same_attribute_twice_is_refused() {
        let mut bytes = fixtures::manifest(&sample());
        // `split`, the last attribute, gets the name of `package` before it. Two parts of 24 bytes
        // follow.
        let at = bytes.len() - 48 - 16;
        let package = u32::from_le_bytes(bytes[at - 20..at - 16].try_into().unwrap());
        bytes[at..at + 4].copy_from_slice(&package.to_le_bytes());
        let error = read(&bytes).unwrap_err().to_string();
        assert!(error.contains("twice"), "{error}");
    }
}
