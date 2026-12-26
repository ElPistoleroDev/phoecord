//! The numbers of one build, from the table of names in its dex.

use crate::dex;
use anyhow::{Context, Result, ensure};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use zip::{ZipArchive, result::ZipError};

/// No `classes*.dex` can be larger than what we read; today's are 11 MB.
const MAX_DEX: u64 = 128 * 1024 * 1024;

/// The numbers this build gives the modules, methods, events and fields we use.
#[derive(Debug, Clone, PartialEq)]
pub struct Names {
    pub(crate) networking: u16,
    pub(crate) request: u16,
    pub(crate) http: u16,
    pub(crate) ws: u16,
    pub(crate) id: u16,
    pub(crate) method: u16,
    pub(crate) url: u16,
    pub(crate) headers: u16,
    pub(crate) status: u16,
    pub(crate) event: u16,
}

const WANTED: [&str; 10] = [
    "Networking",
    "Networking.request",
    "@http",
    "@ws",
    "id",
    "method",
    "url",
    "headers",
    "status",
    "event",
];

impl Names {
    /// From the bytes of the `classes*.dex` that holds the table.
    pub fn from_dex(dex: &[u8]) -> Result<Names> {
        let table = dex::names_table(dex)?.context("the table of names is not in this dex file")?;
        Names::from_table(&table)
    }

    /// From the app's `base.apk`. The dex files are unpacked one by one, in their order, up to
    /// the one that holds the table.
    pub fn from_apk(path: &Path) -> Result<Names> {
        let table = find_in_dex_files(path, dex::names_table)?
            .context("no classes*.dex of base.apk has the table of names")?;
        Names::from_table(&table)
    }

    /// From the table itself. The number of a name is its line. Lines may be empty: names the app
    /// does not use.
    pub fn from_table(table: &str) -> Result<Names> {
        let mut found: [Vec<usize>; WANTED.len()] = Default::default();
        for (line, name) in table.split('\n').enumerate() {
            if let Some(i) = WANTED.iter().position(|w| *w == name) {
                found[i].push(line);
            }
        }
        let list = |bad: fn(usize) -> bool| {
            let names = WANTED.iter().zip(&found).filter(|(_, at)| bad(at.len()));
            names.map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
        };
        let (missing, repeated) = (list(|n| n == 0), list(|n| n > 1));
        ensure!(missing.is_empty(), "the table of names has no {missing}");
        ensure!(
            repeated.is_empty(),
            "the table of names has more than one {repeated}"
        );
        let mut numbers = [0; WANTED.len()];
        for (number, at) in numbers.iter_mut().zip(&found) {
            *number = u16::try_from(at[0]).context("the table of names is too long")?;
        }
        let [
            networking,
            request,
            http,
            ws,
            id,
            method,
            url,
            headers,
            status,
            event,
        ] = numbers;
        Ok(Names {
            networking,
            request,
            http,
            ws,
            id,
            method,
            url,
            headers,
            status,
            event,
        })
    }
}

/// The names of view properties and events in the app's `base.apk`, the number of each being its
/// place: another table than that of [`Names`].
pub fn view_names(apk: &Path) -> Result<Vec<String>> {
    find_in_dex_files(apk, dex::view_names)?
        .context("no classes*.dex of base.apk has the table of views")
}

/// What `find` finds in the first `classes*.dex` that has it.
fn find_in_dex_files<T>(
    path: &Path,
    find: impl Fn(&[u8]) -> Result<Option<T>>,
) -> Result<Option<T>> {
    let file = File::open(path).context("base.apk cannot be opened")?;
    let mut apk = ZipArchive::new(BufReader::new(file)).context("base.apk is not a zip file")?;
    for number in 1.. {
        let name = match number {
            1 => "classes.dex".to_string(),
            n => format!("classes{n}.dex"),
        };
        let entry = match apk.by_name(&name) {
            Ok(entry) => entry,
            Err(ZipError::FileNotFound) => break,
            Err(e) => return Err(e).context(name),
        };
        let size = entry.size();
        ensure!(size <= MAX_DEX, "{name} is too large: {size} bytes");
        let mut dex = Vec::with_capacity(size as usize);
        entry
            .take(MAX_DEX)
            .read_to_end(&mut dex)
            .with_context(|| format!("{name} cannot be unpacked"))?;
        if let Some(found) = find(&dex).with_context(|| name.clone())? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dex::tests::{CODE, build};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const PARTS: [&str; 4] = [
        "other",
        "url\nheaders\n\nstatus\nevent",
        "-\nNetworking\nNetworking.request\n",
        "@http\n@ws\n\nid\nmethod\n",
    ];
    const NAMES: Names = Names {
        networking: 1,
        request: 2,
        http: 3,
        ws: 4,
        id: 6,
        method: 7,
        url: 8,
        headers: 9,
        status: 11,
        event: 12,
    };

    #[test]
    fn a_number_is_the_line_empty_ones_counted() {
        assert_eq!(Names::from_dex(&build(&PARTS, &[&CODE])).unwrap(), NAMES);
        assert!(Names::from_dex(&build(&["other"], &[&CODE])).is_err());
    }

    #[test]
    fn an_error_says_which_names_are_wrong() {
        let error = |table: &str| Names::from_table(table).unwrap_err().to_string();
        assert_eq!(
            error("Networking\nNetworking.request\n@http\nid\nmethod\nheaders\nstatus"),
            "the table of names has no @ws, url, event"
        );
        let whole = PARTS[2].to_string() + PARTS[3] + PARTS[1];
        assert_eq!(Names::from_table(&whole).unwrap(), NAMES);
        assert_eq!(
            error(&(whole.clone() + "\nid")),
            "the table of names has more than one id"
        );
        assert_eq!(
            error(&("\n".repeat(65536) + &whole)),
            "the table of names is too long"
        );
    }

    #[test]
    fn the_apk_is_searched_in_the_order_of_its_dex_files() {
        let path = std::env::temp_dir().join(format!(
            "phoecord-android-bridge-{}.apk",
            std::process::id()
        ));
        let write = |files: &[(&str, &[u8])]| {
            let mut apk = zip::ZipWriter::new(File::create(&path).unwrap());
            for (name, data) in files {
                apk.start_file(*name, SimpleFileOptions::default()).unwrap();
                apk.write_all(data).unwrap();
            }
            apk.finish().unwrap();
        };
        let (other, table) = (build(&["other"], &[]), build(&PARTS, &[&CODE]));
        write(&[
            ("classes2.dex", &table),
            ("classes.dex", &other),
            // Behind the table: never looked at.
            ("classes3.dex", b"broken"),
        ]);
        let found = Names::from_apk(&path);
        write(&[("classes.dex", &other), ("res/a", b"x")]);
        let none = Names::from_apk(&path);
        std::fs::write(&path, b"no zip").unwrap();
        let no_zip = Names::from_apk(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(found.unwrap(), NAMES);
        assert_eq!(
            none.unwrap_err().to_string(),
            "no classes*.dex of base.apk has the table of names"
        );
        assert!(no_zip.is_err());
        assert!(Names::from_apk(&path).is_err());
    }
}
