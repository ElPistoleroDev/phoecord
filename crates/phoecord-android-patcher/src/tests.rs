//! The whole way from APKs to signed APKs, on small ones made here: nothing of Discord's is in
//! this repository. The signature is checked by code that shares nothing with `sign.rs`.

use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};
use tempfile::TempDir;
use x509_parser::prelude::{AlgorithmIdentifier, FromDer, X509Certificate};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::needed::tests::tiny_elf;
use crate::{ADDED_ENTRY, Job, Patched, Progress, TARGET_ENTRY, patch, sdk};

/// The keystores in `testdata`, and the SHA-256 `keytool -list -v` prints for their certificates.
const KEYTOOL: (&[u8], &str) = (
    include_bytes!("../testdata/keytool-pkcs12.jks"),
    "d6075578c1583325ace142df1cd34b6dc8c8cdd1db8701a2e2411824f167e7f7",
);
const KEYTOOL_OLD: (&[u8], &str) = (
    include_bytes!("../testdata/keytool-pkcs12-old.jks"),
    "1414481fc8db7e3586b208e5322a96551d4d409c711a3b9814226cc34927bda2",
);
const KEYTOOL_JAVA8: (&[u8], &str) = (
    include_bytes!("../testdata/keytool-java8.jks"),
    "18079ceb6aa8a57fd8792307c840ff24142b1d0732476fca06774d581873a051",
);

/// A binary `AndroidManifest.xml` with nothing but `<manifest package="...">`, as `aapt2` lays it
/// out; real enough for `apksigner`.
fn manifest(package: &str) -> Vec<u8> {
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

    let texts = ["manifest", "package", package];
    let mut offsets = Vec::new();
    let mut pool = Vec::new();
    for text in texts {
        offsets.push(pool.len() as u32);
        pool.extend((text.len() as u16).to_le_bytes());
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
    let mut element = words(&[none, 0]);
    // Attributes: where they start, how long one is, how many; no id, class or style.
    element.extend([20u16, 20, 1, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
    // One attribute, `package`, whose value is string 2.
    element.extend(words(&[none, 1, 2, 0x0300_0008, 2]));
    let start = chunk(0x0102, &words(&[1, none]), &element);
    let end = chunk(0x0103, &words(&[1, none]), &words(&[none, 0]));
    chunk(3, &[], &[strings, start, end].concat())
}

/// A name, the bytes, whether they are compressed.
type Entry<'a> = (&'a str, &'a [u8], bool);

fn write_zip(path: &Path, entries: &[Entry]) {
    let mut writer = ZipWriter::new(File::create(path).unwrap());
    for (name, bytes, compressed) in entries {
        let method = if *compressed {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        let options = SimpleFileOptions::default().compression_method(method);
        writer.start_file(*name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap();
}

/// A little Discord: a base and the split with the library, a loader, a place for the results.
struct Fake {
    dir: TempDir,
    apks: Vec<PathBuf>,
    loader: Vec<u8>,
}

impl Fake {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let apks = ["base.apk", "split_config.arm64_v8a.apk"].map(|name| dir.path().join(name));
        let manifest = manifest("com.discord");
        // More than two chunks of 1 MB, and no multiple of one.
        let large: Vec<u8> = (0..2_500_001u32).map(|i| (i * 7 + i / 251) as u8).collect();
        write_zip(
            &apks[0],
            &[
                ("AndroidManifest.xml", &manifest, true),
                ("classes.dex", &large, false),
                ("resources.arsc", b"table", false),
                ("META-INF/MANIFEST.MF", b"signed", true),
                ("META-INF/services/x", b"impl", false),
                ("stamp-cert-sha256", b"stamp", false),
            ],
        );
        write_zip(
            &apks[1],
            &[
                ("AndroidManifest.xml", &manifest, true),
                ("a", b"1", false),
                (TARGET_ENTRY, &tiny_elf(&["liblog.so", "libc.so"]), false),
                ("lib/arm64-v8a/libother.so", b"other", false),
            ],
        );
        Self {
            dir,
            apks: apks.into(),
            loader: tiny_elf(&["libc.so"]),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn with_key(self, keystore: &[u8]) -> Self {
        fs::write(self.path("key.jks"), keystore).unwrap();
        self
    }

    fn patch(&self) -> anyhow::Result<Patched> {
        patch(
            &Job {
                apks: &self.apks,
                loader: &self.loader,
                keystore: &self.path("key.jks"),
                out: &self.path("out"),
            },
            |_| {},
        )
    }

    fn error(&self) -> String {
        format!("{:#}", self.patch().unwrap_err())
    }

    /// Every file in the output folder, unfinished ones too.
    fn left(&self) -> usize {
        fs::read_dir(self.path("out")).map_or(0, Iterator::count)
    }
}

fn entry(apk: &Path, name: &str) -> Option<Vec<u8>> {
    let mut archive = ZipArchive::new(File::open(apk).unwrap()).unwrap();
    let index = archive.index_for_name(name)?;
    let mut bytes = Vec::new();
    archive
        .by_index(index)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    Some(bytes)
}

fn number(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

/// Takes one item with its length in front off `bytes`.
fn item<'a>(bytes: &mut &'a [u8]) -> Result<&'a [u8], String> {
    let (length, rest) = bytes.split_first_chunk().ok_or("no length")?;
    let (item, rest) = rest
        .split_at_checked(u32::from_le_bytes(*length) as usize)
        .ok_or("an item too long")?;
    *bytes = rest;
    Ok(item)
}

/// Checks the v2 signature as Android does and returns the SHA-256 of the signer's certificate.
fn verify(apk: &[u8]) -> Result<String, String> {
    let end = apk.len() - 22;
    let central = number(apk, end + 16);
    if &apk[end..end + 4] != b"PK\x05\x06" || central + number(apk, end + 12) != end {
        return Err("no end record".into());
    }
    if &apk[central - 16..central] != b"APK Sig Block 42" {
        return Err("no signing block".into());
    }
    let size = number(apk, central - 24);
    let block = central - size - 8;
    if number(apk, block) != size {
        return Err("two sizes".into());
    }
    // One pair: 8 bytes of length, 4 of id, the signers.
    let pair = &apk[block + 8..central - 24];
    if number(pair, 0) != pair.len() - 8 || number(pair, 8) != 0x7109_871A {
        return Err("not one v2 block".into());
    }
    let mut value = &pair[12..];
    let mut signers = item(&mut value)?;
    let mut signer = item(&mut signers)?;
    if !value.is_empty() || !signers.is_empty() {
        return Err("more than one signer".into());
    }
    let signed_data = item(&mut signer)?;
    let mut signature = item(&mut item(&mut signer)?)?;
    let public_key = item(&mut signer)?;

    let mut rest = signed_data;
    let mut digest = item(&mut item(&mut rest)?)?;
    let certificate = item(&mut item(&mut rest)?)?;
    let attributes = item(&mut rest)?;
    if !attributes.is_empty() || !rest.is_empty() || !signer.is_empty() {
        return Err("something more in the signer".into());
    }

    // The signature, with the certificate's key.
    let (_, parsed) = X509Certificate::from_der(certificate).map_err(|err| err.to_string())?;
    if parsed.public_key().raw != public_key {
        return Err("another public key".into());
    }
    let algorithm = number(signature, 0);
    signature = &signature[4..];
    // The algorithms' identifiers in DER: sha256WithRSAEncryption, ecdsa-with-SHA256.
    let identifier: &[u8] = match algorithm {
        0x0103 => b"\x30\x0d\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x0b\x05\x00",
        0x0201 => b"\x30\x0a\x06\x08\x2a\x86\x48\xce\x3d\x04\x03\x02",
        other => return Err(format!("algorithm {other:#x}")),
    };
    let (_, identifier) = AlgorithmIdentifier::from_der(identifier).unwrap();
    let signature = x509_parser::der_parser::asn1_rs::BitString::new(0, item(&mut signature)?);
    x509_parser::verify::verify_signature(
        parsed.public_key(),
        &identifier,
        &signature,
        signed_data,
    )
    .map_err(|_| "the signature is wrong")?;

    // The digest of the three sections, with the end record as if there were no block.
    if number(digest, 0) != algorithm {
        return Err("another algorithm".into());
    }
    digest = &digest[4..];
    let mut end_record = apk[end..].to_vec();
    end_record[16..20].copy_from_slice(&(block as u32).to_le_bytes());
    let sections = [&apk[..block], &apk[central..end], &end_record];
    let chunks: Vec<&[u8]> = sections.iter().flat_map(|s| s.chunks(1 << 20)).collect();
    let mut all = Sha256::new();
    all.update([0x5A]);
    all.update((chunks.len() as u32).to_le_bytes());
    for chunk in chunks {
        let mut one = Sha256::new();
        one.update([0xA5]);
        one.update((chunk.len() as u32).to_le_bytes());
        one.update(chunk);
        all.update(one.finalize());
    }
    if item(&mut digest)? != &all.finalize()[..] {
        return Err("the contents are not what was signed".into());
    }
    Ok(hex(&Sha256::digest(certificate)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn certificate_of(apk: &Path) -> String {
    verify(&fs::read(apk).unwrap()).unwrap_or_else(|err| panic!("{}: {err}", apk.display()))
}

#[test]
fn patches_aligns_and_signs_every_apk() {
    let fake = Fake::new();
    let mut steps = Vec::new();
    let patched = patch(
        &Job {
            apks: &fake.apks,
            loader: &fake.loader,
            keystore: &fake.path("key.jks"),
            out: &fake.path("out"),
        },
        |step| {
            steps.push(match step {
                Progress::KeyMade(_) => "key".to_owned(),
                Progress::Signed { done, total, .. } => format!("{done}/{total}"),
            });
        },
    )
    .unwrap();
    assert_eq!(steps, ["key", "1/2", "2/2"]);
    assert!(patched.new_key);
    assert_eq!(fake.left(), 2);
    let [base, split] = &patched.apks[..] else {
        panic!("{:?}", patched.apks);
    };
    assert_eq!(certificate_of(base), certificate_of(split));

    // What belongs to the old signature is gone, the rest is as it was.
    assert_eq!(entry(base, "META-INF/MANIFEST.MF"), None);
    assert_eq!(entry(base, "stamp-cert-sha256"), None);
    for name in ["AndroidManifest.xml", "classes.dex", "META-INF/services/x"] {
        assert_eq!(entry(base, name), entry(&fake.apks[0], name), "{name}");
    }
    assert_eq!(
        entry(split, TARGET_ENTRY).unwrap(),
        tiny_elf(&["libpcl.so", "libc.so"])
    );
    assert_eq!(entry(split, ADDED_ENTRY).unwrap(), fake.loader);

    for apk in [base, split] {
        let mut archive = ZipArchive::new(File::open(apk).unwrap()).unwrap();
        for i in 0..archive.len() {
            let entry = archive.by_index(i).unwrap();
            let name = entry.name().unwrap().into_owned();
            let align = match entry.compression() {
                CompressionMethod::Stored if name.ends_with(".so") => 16384,
                CompressionMethod::Stored => 4,
                _ => 1,
            };
            assert_eq!(entry.data_start().unwrap() % align, 0, "{name}");
        }
    }
}

#[test]
fn a_changed_byte_breaks_the_signature() {
    let fake = Fake::new();
    let signed = fs::read(&fake.patch().unwrap().apks[1]).unwrap();
    verify(&signed).unwrap();
    let end = signed.len() - 22;
    let central = number(&signed, end + 16);
    // In the entries, the signed data, the signature, the central directory, the end record.
    let block = central - number(&signed, central - 24) - 8;
    for at in [0, block / 2, block - 1, block + 60, central + 12, end + 8] {
        let mut changed = signed.clone();
        changed[at] ^= 1;
        assert!(verify(&changed).is_err(), "byte {at}");
    }
}

#[test]
fn the_same_key_signs_every_time() {
    let fake = Fake::new();
    let first = fake.patch().unwrap();
    let certificate = certificate_of(&first.apks[0]);
    // The results of the first run are replaced.
    let second = fake.patch().unwrap();
    assert!(!second.new_key);
    assert_eq!(second.apks, first.apks);
    assert_eq!(certificate_of(&second.apks[0]), certificate);
    assert_ne!(
        certificate_of(&Fake::new().patch().unwrap().apks[0]),
        certificate
    );
}

#[test]
fn keys_made_by_keytool_go_on_signing() {
    for (keystore, certificate) in [KEYTOOL, KEYTOOL_OLD] {
        let fake = Fake::new().with_key(keystore);
        let patched = fake.patch().unwrap();
        assert!(!patched.new_key);
        for apk in &patched.apks {
            assert_eq!(certificate_of(apk), certificate);
        }
        assert_eq!(fs::read(fake.path("key.jks")).unwrap(), keystore);
    }
}

#[test]
fn a_java_8_key_is_left_to_apksigner() {
    let fake = Fake::new().with_key(KEYTOOL_JAVA8.0);
    if sdk::find_tool("apksigner").is_err() && sdk::find_tool("apksigner.bat").is_err() {
        let error = fake.error();
        assert!(error.contains("old format of Java 8"), "{error}");
        assert!(error.contains("apksigner"), "{error}");
        assert_eq!(fake.left(), 0);
    }
    assert_eq!(fs::read(fake.path("key.jks")).unwrap(), KEYTOOL_JAVA8.0);
}

#[test]
fn refuses_what_is_not_an_original_discord() {
    let good = manifest("com.discord");
    let elf = tiny_elf(&["liblog.so"]);
    let library = (TARGET_ENTRY, &elf[..], false);
    let cases: [(&[Entry], &str); 8] = [
        (&[library], "it has no AndroidManifest.xml"),
        (
            &[
                ("AndroidManifest.xml", &manifest("com.other"), true),
                library,
            ],
            "not an APK of Discord",
        ),
        (
            &[("AndroidManifest.xml", &good, true)],
            "none of the inputs holds",
        ),
        (
            &[
                ("AndroidManifest.xml", &good, true),
                library,
                (ADDED_ENTRY, &elf, false),
            ],
            "already patched",
        ),
        (
            &[
                ("AndroidManifest.xml", &good, true),
                (TARGET_ENTRY, &elf, true),
            ],
            "is compressed",
        ),
        (
            &[
                ("AndroidManifest.xml", &good, true),
                (TARGET_ENTRY, &tiny_elf(&["libc.so"]), false),
            ],
            "not one this patcher knows",
        ),
        (
            &[
                ("AndroidManifest.xml", &good, true),
                library,
                ("../outside", b"x", false),
            ],
            "a name no APK should have",
        ),
        (
            &[
                ("AndroidManifest.xml", &good, true),
                library,
                ("a\\b", b"x", false),
            ],
            "a name no APK should have",
        ),
    ];
    let mut fake = Fake::new();
    fake.apks.truncate(1);
    for (entries, want) in cases {
        write_zip(&fake.apks[0], entries);
        let error = fake.error();
        assert!(error.contains(want), "{want}: {error}");
    }
    fs::write(&fake.apks[0], b"no zip at all").unwrap();
    assert!(fake.error().contains("not a zip file"));

    let mut fake = Fake::new();
    fake.loader = b"no library".to_vec();
    assert!(fake.error().contains("not a 64-bit ARM library"));
    // Nothing was written, and no key was made for nothing.
    assert!(!fake.path("out").exists());
    assert!(!fake.path("key.jks").exists());
}

#[test]
fn patched_apks_are_refused_as_input() {
    let mut fake = Fake::new();
    let patched = fake.patch().unwrap();
    fs::rename(fake.path("out"), fake.path("first")).unwrap();
    fake.apks = patched
        .apks
        .iter()
        .map(|apk| fake.path("first").join(apk.file_name().unwrap()))
        .collect();
    assert!(fake.error().contains("already patched"));
}

/// A copy whose bytes do not match its checksum fails after the work has started.
#[test]
fn a_failure_on_the_way_leaves_nothing() {
    let fake = Fake::new();
    let mut bytes = fs::read(&fake.apks[1]).unwrap();
    let at = bytes.windows(5).position(|part| part == b"other").unwrap();
    // The name `libother.so` comes first; the contents are the next match.
    let at = at
        + 5
        + bytes[at + 5..]
            .windows(5)
            .position(|p| p == b"other")
            .unwrap();
    bytes[at] ^= 1;
    fs::write(&fake.apks[1], bytes).unwrap();
    let error = fake.error();
    assert!(
        error.contains("copying lib/arm64-v8a/libother.so"),
        "{error}"
    );
    assert_eq!(fake.left(), 0);
}

#[test]
fn damaged_zips_do_not_panic() {
    let mut fake = Fake::new();
    fake.apks.remove(0);
    fs::write(fake.path("key.jks"), KEYTOOL.0).unwrap();
    let whole = fs::read(&fake.apks[0]).unwrap();
    // The first local header, and the whole central directory with the end record.
    let central = number(&whole, whole.len() - 6);
    let step = 3;
    for at in (0..64).chain((central..whole.len()).step_by(step)) {
        for bad in [0, 0xFF] {
            let mut bytes = whole.clone();
            bytes[at] = bad;
            fs::write(&fake.apks[0], bytes).unwrap();
            check_only(&fake.apks[0]);
        }
    }
    for length in (0..whole.len()).step_by(97) {
        fs::write(&fake.apks[0], &whole[..length]).unwrap();
        check_only(&fake.apks[0]);
    }
}

/// Everything that reads an input, without the slow opening of a key.
fn check_only(apk: &Path) {
    let to = apk.with_extension("rebuilt");
    if crate::apk::check(apk).is_ok() {
        let _ = crate::apk::read_stored(apk, TARGET_ENTRY);
        let _ = crate::apk::rebuild(apk, &to, None);
        let _ = fs::remove_file(to);
    }
}

#[test]
fn a_name_that_is_there_twice_is_refused() {
    let fake = Fake::new();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for name in ["AndroidManifest.xml", "same-1", "same-2"] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&manifest("com.discord")).unwrap();
    }
    let mut bytes = writer.finish().unwrap().into_inner();
    while let Some(at) = bytes.windows(6).position(|part| part == b"same-2") {
        bytes[at + 5] = b'1';
    }
    fs::write(&fake.apks[0], bytes).unwrap();
    assert!(fake.error().contains("repeat or overlap"));
}

/// Android's own tools on our results: `apksigner` and `zipalign` of the SDK, which CI's image
/// has. `cargo test -p phoecord-android-patcher apksigner_accepts -- --ignored`
#[test]
#[ignore = "needs the Android SDK build-tools (35 or newer) and Java"]
fn apksigner_accepts_the_results() {
    let zipalign = sdk::find_tool(if cfg!(windows) {
        "zipalign.exe"
    } else {
        "zipalign"
    })
    .unwrap();
    let keys = [
        ("a new key", None),
        ("keytool", Some(KEYTOOL)),
        ("keytool before 16", Some(KEYTOOL_OLD)),
        ("keytool of Java 8, through apksigner", Some(KEYTOOL_JAVA8)),
    ];
    for (what, key) in keys {
        let mut fake = Fake::new();
        if let Some((keystore, _)) = key {
            fake = fake.with_key(keystore);
        }
        let tool = sdk::ApkSigner::find(&fake.path("key.jks")).unwrap();
        for apk in fake.patch().unwrap().apks {
            let said = tool.verify(&apk).unwrap();
            println!("{what}, {}:\n{said}", apk.display());
            let certificate = match key {
                Some((_, certificate)) => certificate.to_owned(),
                None => certificate_of(&apk),
            };
            assert!(said.contains(&certificate), "{what}: {said}");
            sdk::run(
                Command::new(&zipalign)
                    .args(["-c", "-P", "16", "4"])
                    .arg(&apk),
            )
            .unwrap();
        }
    }
}
