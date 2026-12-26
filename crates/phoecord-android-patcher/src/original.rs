//! What an APK that did not come from a phone is, before anybody takes it for Discord's.

use std::fmt;
use std::path::Path;

use crate::manifest::{self, Manifest};
use crate::{ADDED_ENTRY, DISCORD_CERTIFICATE, TARGET_ENTRY, apk, verify};

/// An APK of `com.discord` that nobody changed since it was signed. By whom is for the caller to
/// judge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Original {
    /// The split's name, such as `config.arm64_v8a`; none in `base.apk`.
    pub split: Option<String>,
    pub version_code: u64,
    /// As the file says it: not cleaned.
    pub version_name: Option<String>,
    /// The SHA-256 of the signer's certificate.
    pub certificate: [u8; 32],
    /// Why the signature proves nothing, if so: the certificate is then only a claim.
    pub doubt: Option<String>,
    /// It holds the 64-bit ARM library the loader goes next to.
    pub has_library: bool,
}

/// Why an APK is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unfit {
    /// No APK, or a damaged one.
    NotApk(String),
    /// Another app's.
    OtherPackage,
    /// PhoeCord is in it already.
    Patched,
    /// Not signed, or changed since.
    Signature(String),
}

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotApk(why) => write!(f, "not an APK: {why}"),
            Self::OtherPackage => f.write_str("not an APK of Discord"),
            Self::Patched => f.write_str("already patched with PhoeCord"),
            Self::Signature(why) => write!(f, "not as its signer left it: {why}"),
        }
    }
}

impl std::error::Error for Unfit {}

/// Reads an APK and checks its signature over the whole file. Trusts nothing in it.
pub fn inspect(path: &Path) -> Result<Original, Unfit> {
    let damaged = |error: anyhow::Error| Unfit::NotApk(format!("{error:#}"));
    let mut archive = apk::open(path).map_err(damaged)?;
    apk::check_entries(&mut archive).map_err(damaged)?;
    let bytes = apk::manifest(&mut archive).map_err(damaged)?;
    let Manifest {
        package,
        split,
        version_code,
        version_name,
    } = manifest::read(&bytes)
        .map_err(|error| Unfit::NotApk(format!("{}: {error:#}", apk::MANIFEST)))?;
    if package != apk::PACKAGE {
        return Err(Unfit::OtherPackage);
    }
    if archive.index_for_name(ADDED_ENTRY).is_some() {
        return Err(Unfit::Patched);
    }
    let has_library = archive.index_for_name(TARGET_ENTRY).is_some();
    let signed = std::fs::File::open(path)
        .map_err(anyhow::Error::from)
        .and_then(|mut file| verify::certificate(&mut file, DISCORD_CERTIFICATE))
        .map_err(|error| Unfit::Signature(format!("{error:#}")))?;
    Ok(Original {
        split,
        version_code,
        version_name,
        certificate: signed.certificate,
        doubt: signed.doubt,
        has_library,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Cursor;
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;
    use crate::fixtures::{self, Signer};

    fn discord() -> Manifest {
        Manifest {
            package: "com.discord".into(),
            split: Some("config.arm64_v8a".into()),
            version_code: 361_205,
            version_name: None,
        }
    }

    fn write(
        manifest: &Manifest,
        entries: &[(&str, &[u8])],
        signer: &Signer,
    ) -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.apk");
        fs::write(&path, fixtures::apk(manifest, entries)).unwrap();
        signer.sign(&path);
        (dir, path)
    }

    #[test]
    fn tells_what_an_apk_is() {
        let signer = Signer::new();
        // More than one chunk.
        let large = vec![7; 1_500_000];
        let entries = [(TARGET_ENTRY, &b"library"[..]), ("a", &large)];
        let (_dir, path) = write(&discord(), &entries, &signer);
        let original = Original {
            split: Some("config.arm64_v8a".into()),
            version_code: 361_205,
            version_name: None,
            certificate: signer.certificate(),
            doubt: None,
            has_library: true,
        };
        assert_eq!(inspect(&path).unwrap(), original);
        // The same with v3, which counts before v2.
        fs::write(&path, fixtures::apk(&discord(), &entries)).unwrap();
        signer.sign_v3(&path);
        assert_eq!(inspect(&path).unwrap(), original);
    }

    #[test]
    fn an_rsa_signature_is_checked_too() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("key.jks");
        fs::write(&key, include_bytes!("../testdata/keytool-pkcs12.jks")).unwrap();
        let signer = Signer::open(&key);
        let (_dir, path) = write(&discord(), &[], &signer);
        assert_eq!(inspect(&path).unwrap().certificate, signer.certificate());
    }

    #[test]
    fn tells_why_an_apk_is_not_taken() {
        let signer = Signer::new();
        let mut other = discord();
        other.package = "com.discord.other".into();
        let (_dir, path) = write(&other, &[], &signer);
        assert_eq!(inspect(&path), Err(Unfit::OtherPackage));
        let (_dir, path) = write(&discord(), &[(ADDED_ENTRY, b"x")], &signer);
        assert_eq!(inspect(&path), Err(Unfit::Patched));
        fs::write(&path, fixtures::apk(&discord(), &[])).unwrap();
        assert!(matches!(inspect(&path), Err(Unfit::Signature(_))));
        fs::write(&path, b"no zip").unwrap();
        assert!(matches!(inspect(&path), Err(Unfit::NotApk(_))));
        assert!(matches!(
            inspect(&path.with_extension("none")),
            Err(Unfit::NotApk(_))
        ));
    }

    /// Whatever is changed after signing, with either scheme, it is noticed.
    #[test]
    fn no_changed_byte_is_taken() {
        let signer = Signer::new();
        let mut manifest = discord();
        manifest.version_name = Some("361.5".into());
        let entries = [("a", &b"some contents"[..])];
        for v3 in [false, true] {
            let (_dir, path) = write(&manifest, &entries, &signer);
            if v3 {
                fs::write(&path, fixtures::apk(&manifest, &entries)).unwrap();
                signer.sign_v3(&path);
            }
            let good = inspect(&path).unwrap();
            let whole = fs::read(&path).unwrap();
            let certificate = |bytes: &[u8]| verify::certificate(&mut Cursor::new(bytes), "");
            let block = fixtures::block(&whole);
            for at in 0..whole.len() {
                let mut bytes = whole.clone();
                bytes[at] ^= 0x41;
                // Bytes of the frame around the signatures may not matter; what they sign does.
                if let Ok(signer) = certificate(&bytes) {
                    assert_eq!(signer.certificate, good.certificate, "byte {at}");
                    assert!(block.contains(&at), "byte {at} is not covered");
                }
            }
            for length in 0..whole.len() {
                assert!(certificate(&whole[..length]).is_err());
            }
        }
    }

    /// A block with Discord's certificate but the signature of somebody else.
    #[test]
    fn a_borrowed_certificate_is_not_enough() {
        let (discords, thief) = (Signer::new(), Signer::new());
        let (_dir, path) = write(&discord(), &[], &discords);
        let real = fs::read(&path).unwrap();
        let block = real[fixtures::block(&real)].to_vec();
        // The whole block moved onto another APK.
        let other = fixtures::apk(&discord(), &[("evil", b"x")]);
        fs::write(&path, fixtures::insert_block(&other, &block)).unwrap();
        assert!(matches!(inspect(&path), Err(Unfit::Signature(_))));
        // The certificate in a block signed with another key.
        fs::write(&path, &other).unwrap();
        thief.sign_as(&discords, &path);
        assert!(matches!(inspect(&path), Err(Unfit::Signature(_))));
    }
}
