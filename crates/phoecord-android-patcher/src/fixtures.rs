//! Small APKs for tests, here and in `phoecord-android-install`: nothing of Discord's is in this
//! repository. Built only for tests; everything panics on an error.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::ops::Range;
use std::path::Path;

use getrandom::SysRng;
use ring::digest::{SHA256, digest};
use rsa::pkcs1::EncodeRsaPublicKey;
use rsa::{Pkcs1v15Sign, PrivateKey};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::key::{Key, Pair};
pub use crate::manifest::Manifest;
use crate::sign::{self, prefixed};

/// A binary `AndroidManifest.xml` with nothing but its root element, as `aapt2` lays it out.
pub fn manifest(manifest: &Manifest) -> Vec<u8> {
    let chunk = |kind: u16, header: &[u8], body: &[u8]| {
        let header_len = 8 + header.len();
        let mut out = Vec::new();
        out.extend(kind.to_le_bytes());
        out.extend((header_len as u16).to_le_bytes());
        out.extend(((header_len + body.len()) as u32).to_le_bytes());
        out.extend(header);
        out.extend(body);
        out
    };
    let words = |words: &[u32]| -> Vec<u8> { words.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let none = u32::MAX;

    // The names of Android's own attributes come first, in the order of their numbers.
    let mut texts = [
        "versionCode",
        "versionName",
        "versionCodeMajor",
        "android",
        "http://schemas.android.com/apk/res/android",
        "manifest",
        "package",
        "split",
    ]
    .map(str::to_owned)
    .to_vec();
    let mut attributes = Vec::new();
    let mut number = |name: u32, value: u32| {
        attributes.extend([4, name, none, 0x1000_0008, value]);
    };
    number(0, manifest.version_code as u32);
    let major = (manifest.version_code >> 32) as u32;
    if major > 0 {
        number(2, major);
    }
    let mut text = |space: u32, name: u32, value: &str| {
        texts.push(value.to_owned());
        let index = texts.len() as u32 - 1;
        attributes.extend([space, name, index, 0x0300_0008, index]);
    };
    if let Some(name) = &manifest.version_name {
        text(4, 1, name);
    }
    text(none, 6, &manifest.package);
    if let Some(split) = &manifest.split {
        text(none, 7, split);
    }

    let mut offsets = Vec::new();
    let mut pool = Vec::new();
    for text in &texts {
        offsets.push(pool.len() as u32);
        pool.extend((text.encode_utf16().count() as u16).to_le_bytes());
        pool.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        pool.extend([0, 0]);
    }
    pool.resize(pool.len().next_multiple_of(4), 0);
    let count = texts.len() as u32;
    let strings = chunk(
        1,
        &words(&[count, 0, 0, 28 + 4 * count, 0]),
        &[words(&offsets), pool].concat(),
    );
    let known = chunk(
        0x0180,
        &[],
        &words(&[0x0101_021B, 0x0101_021C, 0x0101_0576]),
    );
    let line = words(&[1, none]);
    let space = |kind| chunk(kind, &line, &words(&[3, 4]));
    let mut element = words(&[none, 5]);
    // Attributes: where they start, how long one is, how many; no id, class or style.
    let count = (attributes.len() / 5) as u16;
    let about = [20u16, 20, count, 0, 0, 0];
    element.extend(about.iter().flat_map(|v| v.to_le_bytes()));
    element.extend(words(&attributes));
    let parts = [
        strings,
        known,
        space(0x0100),
        chunk(0x0102, &line, &element),
        chunk(0x0103, &line, &words(&[none, 5])),
        space(0x0101),
    ];
    chunk(3, &[], &parts.concat())
}

/// An APK that is not signed, with everything in it stored.
pub fn apk(about: &Manifest, entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let manifest = manifest(about);
    for (name, bytes) in [("AndroidManifest.xml", &manifest[..])]
        .iter()
        .chain(entries)
    {
        writer.start_file(*name, stored).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// What an APK says about itself, patched or not.
pub fn about(apk: &[u8]) -> Manifest {
    let mut archive = ZipArchive::new(Cursor::new(apk)).unwrap();
    let mut bytes = Vec::new();
    let mut entry = archive.by_name("AndroidManifest.xml").unwrap();
    entry.read_to_end(&mut bytes).unwrap();
    crate::manifest::read(&bytes).unwrap()
}

/// What stands before a SHA-256 hash in a PKCS#1 v1.5 signature.
const SHA256_PREFIX: [u8; 19] =
    *b"\x30\x31\x30\x0d\x06\x09\x60\x86\x48\x01\x65\x03\x04\x02\x01\x05\x00\x04\x20";

/// Somebody who signs APKs.
pub struct Signer {
    certificate: Vec<u8>,
    public_key: Vec<u8>,
    /// The number the scheme gives its signatures.
    algorithm: u32,
    key: Secret,
}

enum Secret {
    Ours(Box<Pair>),
    /// RSA with 1024 bits, which nothing of ours signs with.
    Short(Box<rsa::PrivateKey>),
}

impl rcgen::PublicKeyData for Signer {
    fn der_bytes(&self) -> &[u8] {
        &self.public_key
    }

    fn algorithm(&self) -> &'static rcgen::SignatureAlgorithm {
        &rcgen::PKCS_RSA_SHA256
    }
}

impl rcgen::SigningKey for Signer {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
        Ok(self.sign_bytes(message))
    }
}

impl Signer {
    /// With a new key.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self::open(&dir.path().join("key.jks"))
    }

    pub fn open(keystore: &Path) -> Self {
        match Key::open_or_make(keystore).unwrap().0 {
            Key::Ours(pair) => Self {
                certificate: pair.certificate().to_vec(),
                public_key: pair.public_key().to_vec(),
                algorithm: pair.algorithm_id(),
                key: Secret::Ours(pair),
            },
            Key::Sdk(_) => panic!("a key only apksigner can use"),
        }
    }

    /// With a new RSA key of 1024 bits, as short as Discord's.
    pub fn short() -> Self {
        let key = PrivateKey::new_unchecked(&mut SysRng, 1024).unwrap();
        let public = key.to_public_key().to_pkcs1_der().unwrap();
        let mut signer = Self {
            certificate: Vec::new(),
            public_key: public.as_bytes().to_vec(),
            algorithm: 0x0103,
            key: Secret::Short(Box::new(key)),
        };
        let certificate = rcgen::CertificateParams::default()
            .self_signed(&signer)
            .unwrap();
        signer.certificate = certificate.der().to_vec();
        signer.public_key = rcgen::PublicKeyData::subject_public_key_info(&signer);
        signer
    }

    fn sign_bytes(&self, message: &[u8]) -> Vec<u8> {
        match &self.key {
            Secret::Ours(pair) => pair.sign(message).unwrap(),
            Secret::Short(key) => {
                let hash = digest(&SHA256, message);
                let prefix = Pkcs1v15Sign {
                    hash_len: Some(32),
                    prefix: SHA256_PREFIX.into(),
                };
                key.sign(prefix, hash.as_ref()).unwrap()
            }
        }
    }

    /// The SHA-256 of the certificate.
    pub fn certificate(&self) -> [u8; 32] {
        let digest = digest(&SHA256, &self.certificate);
        digest.as_ref().try_into().unwrap()
    }

    /// Signs with the scheme v2, in place.
    pub fn sign(&self, apk: &Path) {
        match &self.key {
            Secret::Ours(pair) => sign::sign(apk, pair).unwrap(),
            Secret::Short(_) => self.scheme(apk, false, &self.certificate, &self.public_key),
        }
    }

    /// Signs with this key, but names the certificate of `other`.
    pub fn sign_as(&self, other: &Self, apk: &Path) {
        self.scheme(apk, false, &other.certificate, &other.public_key);
    }

    /// Signs with the scheme v3 alone.
    pub fn sign_v3(&self, apk: &Path) {
        self.scheme(apk, true, &self.certificate, &self.public_key);
    }

    fn scheme(&self, apk: &Path, v3: bool, certificate: &[u8], key: &[u8]) {
        let whole = fs::read(apk).unwrap();
        let mut contents = sign::Contents::new(&SHA256);
        let end = whole.len() - 22;
        let central = word(&whole, end + 16);
        for mut section in [&whole[..central], &whole[central..end], &whole[end..]] {
            contents.add(&mut section).unwrap();
        }
        let p = |parts: &[&[u8]]| prefixed(parts).unwrap();
        let id = self.algorithm.to_le_bytes();
        let listed = |bytes: &[u8]| p(&[&p(&[&id, &p(&[bytes])])]);
        // From Android 9 to all that will come.
        let versions = [28u32, i32::MAX as u32].map(u32::to_le_bytes).concat();
        let versions = if v3 { &versions[..] } else { &[] };
        let signed = [
            &listed(contents.finish().unwrap().as_ref())[..],
            &p(&[&p(&[certificate])]),
            versions,
            &p(&[]),
        ]
        .concat();
        let signature = listed(&self.sign_bytes(&signed));
        let signers = p(&[&p(&[&p(&[&signed]), versions, &signature, &p(&[key])])]);
        let scheme = if v3 { 0xF053_68C0 } else { sign::V2_ID };
        let size = (signers.len() + 36) as u64;
        let block = [
            &size.to_le_bytes()[..],
            &(signers.len() as u64 + 4).to_le_bytes(),
            &scheme.to_le_bytes(),
            &signers,
            &size.to_le_bytes(),
            sign::BLOCK_MAGIC,
        ]
        .concat();
        fs::write(apk, insert_block(&whole, &block)).unwrap();
    }
}

fn word(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

/// Where the signing block of a signed APK is.
pub fn block(apk: &[u8]) -> Range<usize> {
    let central = word(apk, apk.len() - 6);
    central - word(apk, central - 24) - 8..central
}

/// Puts a signing block into an APK without one.
pub fn insert_block(apk: &[u8], block: &[u8]) -> Vec<u8> {
    let end = apk.len() - 22;
    let central = word(apk, end + 16);
    let mut out = [&apk[..central], block, &apk[central..]].concat();
    let at = out.len() - 6;
    out[at..at + 4].copy_from_slice(&((central + block.len()) as u32).to_le_bytes());
    out
}
