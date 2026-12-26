//! The signing key: one per user, made on first use and kept, because Android takes an APK as an
//! update only if it is signed with the key of the copy it replaces.
//!
//! It is a file in the format of Java's `keytool`, which made these keys before 5.4.4:
//!
//! - PKCS#12, what `keytool` has written since Java 9 whatever the file is called, is read here,
//!   and new keys are written in it too, so that Android's own tools can still use them.
//! - Java 8 wrote Sun's own format, and a file may hold a kind of key that is not signed with
//!   here. Such a keystore still works through `apksigner` (`sdk.rs`), which needs the Android SDK
//!   and Java.
//!
//! A keystore that can't be read is an error, never a reason to make another key. No error and no
//! message holds anything of the key.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow, bail, ensure};
use p12_keystore::{Certificate, KeyStore, KeyStoreEntry, Pkcs12ImportPolicy, PrivateKeyChain};
use ring::rand::SystemRandom;
use ring::signature::{self, EcdsaKeyPair, RsaKeyPair, UnparsedPublicKey, VerificationAlgorithm};
use x509_parser::prelude::{FromDer, X509Certificate};

use crate::sdk::ApkSigner;
use crate::sign;

pub(crate) const ALIAS: &str = "phoecord";
/// A local, throwaway password for a key that exists only to let one person sideload their own
/// patched copy of their own app; it protects nothing a stranger could use against them.
pub(crate) const PASSWORD: &str = "phoecord-android-trial";

/// A keystore with one key is about 2 KB.
const MAX_KEYSTORE: u64 = 1 << 20;
/// How the files of Java 8 start (JKS, and JCEKS beside it).
const JAVA8_MAGIC: [&[u8]; 2] = [&[0xFE, 0xED, 0xFE, 0xED], &[0xCE, 0xCE, 0xCE, 0xCE]];

/// `~/.local/share/phoecord/android-signing.jks` (or the platform's equivalent): next to other
/// local app data, never inside the repository, because a signing key is not something to
/// commit even when it is this disposable.
pub fn default_path() -> anyhow::Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("no local data directory on this platform")?
        .join("phoecord")
        .join("android-signing.jks"))
}

/// How the APKs are signed: by us, or by `apksigner` for a keystore we can't use ourselves.
pub enum Key {
    Ours(Box<Pair>),
    Sdk(ApkSigner),
}

impl Key {
    /// The key at `path`, and whether it had to be made.
    pub fn open_or_make(path: &Path) -> anyhow::Result<(Self, bool)> {
        // Not `exists`: it also says no when the file is there but can't be looked at.
        let there = path
            .try_exists()
            .with_context(|| format!("looking for the signing key {}", path.display()))?;
        if !there {
            make(path).with_context(|| format!("making a signing key at {}", path.display()))?;
        }
        let key =
            Self::open(path).with_context(|| format!("the signing key {}", path.display()))?;
        Ok((key, !there))
    }

    fn open(path: &Path) -> anyhow::Result<Self> {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_KEYSTORE)
            .read_to_end(&mut bytes)?;
        if JAVA8_MAGIC.iter().any(|magic| bytes.starts_with(magic)) {
            return ApkSigner::find(path)
                .map(Self::Sdk)
                .context("it is in the old format of Java 8, which only apksigner can use");
        }
        let store = KeyStore::from_pkcs12(&bytes, PASSWORD, Pkcs12ImportPolicy::Strict)
            .map_err(|err| anyhow!("can't be read ({err}); no other key was made"))?;
        let chain = store
            .entries()
            .find_map(|(alias, entry)| match entry {
                KeyStoreEntry::PrivateKeyChain(chain) if alias.eq_ignore_ascii_case(ALIAS) => {
                    Some(chain)
                }
                _ => None,
            })
            .with_context(|| format!("holds no key named {ALIAS:?}"))?;
        let certificate = chain.certs().first().context("holds no certificate")?;
        match Pair::new(chain.key().as_der(), certificate.as_der())? {
            Some(pair) => Ok(Self::Ours(Box::new(pair))),
            None => ApkSigner::find(path)
                .map(Self::Sdk)
                .context("it is of a kind that only apksigner can use"),
        }
    }

    /// Signs an aligned APK in place. `spare` is a path in the same folder tree that is free.
    pub fn sign(&self, apk: &Path, spare: &Path) -> anyhow::Result<()> {
        match self {
            Self::Ours(pair) => sign::sign(apk, pair),
            Self::Sdk(tool) => {
                fs::rename(apk, spare)?;
                tool.sign(spare, apk)?;
                fs::remove_file(spare)?;
                Ok(())
            }
        }
    }
}

/// Writes a new key, all of it or nothing, and never over a file that is there by now.
fn make(path: &Path) -> anyhow::Result<()> {
    // P-256: every Android since 7 takes it in a v2 signature. Until 5.4.4 it was RSA.
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
    let mut params = rcgen::CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "PhoeCord Android");
    let certificate = params.self_signed(&key)?;

    let chain = PrivateKeyChain::new(
        vec![1],
        p12_keystore::PrivateKey::from_der(key.serialized_der())?,
        [Certificate::from_der(certificate.der())?],
    );
    let mut store = KeyStore::new();
    store.add_entry(ALIAS, KeyStoreEntry::PrivateKeyChain(chain));
    let bytes = store.writer(PASSWORD).write()?;

    let dir = path.parent().context("not a file's path")?;
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    fs::create_dir_all(dir)?;
    // Only its owner can read it (on Windows by the folder it is in).
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(&bytes)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)?;
    Ok(())
}

/// A key and its certificate that we sign with ourselves.
pub struct Pair {
    secret: Secret,
    certificate: Vec<u8>,
    /// The certificate's `SubjectPublicKeyInfo`, as Android compares it.
    public_key: Vec<u8>,
}

enum Secret {
    Rsa(RsaKeyPair),
    P256(EcdsaKeyPair),
}

impl Pair {
    /// `None` for a kind of key we have no way to sign with.
    fn new(pkcs8: &[u8], certificate: &[u8]) -> anyhow::Result<Option<Self>> {
        let rng = SystemRandom::new();
        let algorithm = &signature::ECDSA_P256_SHA256_ASN1_SIGNING;
        let secret = if let Ok(pair) = RsaKeyPair::from_pkcs8(pkcs8) {
            Secret::Rsa(pair)
        } else if let Ok(pair) = EcdsaKeyPair::from_pkcs8(algorithm, pkcs8, &rng) {
            Secret::P256(pair)
        } else {
            return Ok(None);
        };

        let Ok((_, parsed)) = X509Certificate::from_der(certificate) else {
            bail!("its certificate can't be read");
        };
        let subject = parsed.public_key();
        let pair = Self {
            public_key: subject.raw.to_vec(),
            certificate: certificate.to_vec(),
            secret,
        };
        let verifier: &dyn VerificationAlgorithm = match pair.secret {
            Secret::Rsa(_) => &signature::RSA_PKCS1_2048_8192_SHA256,
            Secret::P256(_) => &signature::ECDSA_P256_SHA256_ASN1,
        };
        let sample = b"PhoeCord";
        ensure!(
            UnparsedPublicKey::new(verifier, &subject.subject_public_key.data)
                .verify(sample, &pair.sign(sample)?)
                .is_ok(),
            "its certificate belongs to another key"
        );
        Ok(Some(pair))
    }

    /// The number the scheme gives this kind of signature, both with SHA-256.
    pub fn algorithm_id(&self) -> u32 {
        match self.secret {
            Secret::Rsa(_) => 0x0103,
            Secret::P256(_) => 0x0201,
        }
    }

    pub fn certificate(&self) -> &[u8] {
        &self.certificate
    }

    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    pub fn sign(&self, message: &[u8]) -> anyhow::Result<Vec<u8>> {
        let rng = SystemRandom::new();
        match &self.secret {
            Secret::Rsa(pair) => {
                let mut signature = vec![0; pair.public().modulus_len()];
                pair.sign(&signature::RSA_PKCS1_SHA256, &rng, message, &mut signature)
                    .map(|()| signature)
            }
            Secret::P256(pair) => pair
                .sign(&rng, message)
                .map(|signature| signature.as_ref().to_vec()),
        }
        .map_err(|_| anyhow!("the signature could not be made"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keystore_that_cannot_be_read_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key.jks");
        for bytes in [&b""[..], b"a key", &[0x30, 0x82, 0xFF, 0xFF]] {
            fs::write(&path, bytes).unwrap();
            let error = format!("{:#}", Key::open_or_make(&path).err().unwrap());
            assert!(error.contains("no other key was made"), "{error}");
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn a_key_is_made_once_and_never_over_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new").join("key.jks");
        let (Key::Ours(first), true) = Key::open_or_make(&path).unwrap() else {
            panic!("not a new key of ours");
        };
        let (Key::Ours(second), false) = Key::open_or_make(&path).unwrap() else {
            panic!("not the same key");
        };
        assert_eq!(first.certificate(), second.certificate());

        let bytes = fs::read(&path).unwrap();
        assert!(make(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        // Nothing half-made is left beside it.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_certificate_of_another_key_is_refused() {
        let [one, other] =
            [(); 2].map(|()| rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap());
        let certificate = rcgen::CertificateParams::default()
            .self_signed(&other)
            .unwrap();
        let error = Pair::new(one.serialized_der(), certificate.der()).err();
        assert!(error.unwrap().to_string().contains("another key"));
        assert!(Pair::new(b"no key", certificate.der()).unwrap().is_none());
    }
}
