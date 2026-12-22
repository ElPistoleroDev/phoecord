//! Reading files so that nobody can change them between the check and the use.

use crate::table::Table;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Opens `path` for reading; while the handle is open nobody can write, replace or delete the file
/// (Windows), nor rename a folder above it.
pub fn open_locked(path: &Path) -> io::Result<File> {
    let mut o = File::options();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        o.share_mode(FILE_SHARE_READ);
    }
    o.open(path)
}

/// At most `limit` bytes of `path`; a bigger file is an error.
pub fn read_limited(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open_locked(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("the file is too big"));
    }
    Ok(bytes)
}

fn hash(file: &mut File) -> io::Result<String> {
    let mut h = Sha256::new();
    let mut buf = vec![0; 64 << 10];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hex(&h.finalize())),
            n => h.update(&buf[..n]),
        }
    }
}

/// Checks every pinned file in `dir`. The handles keep the files as they are: hold them until winws2
/// has started. The error is for the user: it names the file.
pub fn check_all(dir: &Path, table: &Table) -> Result<Vec<File>, String> {
    let mut held = Vec::new();
    for f in &table.files {
        let mut file = open_locked(&dir.join(&f.name))
            .map_err(|e| format!("{} cannot be read (an antivirus?): {e}", f.name))?;
        let got = hash(&mut file).map_err(|e| format!("{} cannot be read: {e}", f.name))?;
        if got != f.sha256 {
            return Err(format!("{} is not the file PhoeCord installed", f.name));
        }
        held.push(file);
    }
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::PinnedFile;

    fn table_of(files: &[(&str, &[u8])]) -> Table {
        Table {
            revision: 1,
            common: vec![],
            strategies: vec![],
            files: files
                .iter()
                .map(|(n, b)| PinnedFile {
                    name: n.to_string(),
                    sha256: sha256_hex(b),
                })
                .collect(),
        }
    }

    #[test]
    fn a_changed_or_missing_file_is_named() {
        let d = tempfile::tempdir().unwrap();
        let t = table_of(&[("a.exe", b"one"), ("b.sys", b"two")]);
        std::fs::write(d.path().join("a.exe"), b"one").unwrap();
        assert!(check_all(d.path(), &t).unwrap_err().contains("b.sys"));
        std::fs::write(d.path().join("b.sys"), b"twO").unwrap();
        assert!(check_all(d.path(), &t).unwrap_err().contains("b.sys"));
        std::fs::write(d.path().join("b.sys"), b"two").unwrap();
        assert_eq!(check_all(d.path(), &t).unwrap().len(), 2);
    }

    #[cfg(windows)]
    #[test]
    fn a_checked_file_cannot_be_replaced_while_held() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.exe");
        std::fs::write(&p, b"one").unwrap();
        let held = check_all(d.path(), &table_of(&[("a.exe", b"one")])).unwrap();
        assert!(std::fs::write(&p, b"evil").is_err());
        assert!(std::fs::remove_file(&p).is_err());
        assert!(std::fs::rename(&p, d.path().join("b.exe")).is_err());
        drop(held);
        std::fs::write(&p, b"free").unwrap();
    }

    #[test]
    fn a_big_file_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x");
        std::fs::write(&p, [0; 11]).unwrap();
        assert!(read_limited(&p, 10).is_err());
        assert_eq!(read_limited(&p, 11).unwrap().len(), 11);
    }
}
