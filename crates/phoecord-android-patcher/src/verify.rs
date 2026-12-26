//! Whether an APK is still what its signer signed, and who that was. The other side of `sign.rs`,
//! and like it written from Android's description of the schemes v2 and v3.
//!
//! Android 9 and later look for v3 first and for v2 only without it, so that is done here too. v1
//! alone does not count: it does not cover the whole file, and no app for a recent Android may
//! have nothing else. A certificate is told only when the signature made with its key covers every
//! byte of the file outside the signing block.

use std::io::{Read, Seek, SeekFrom};

use anyhow::{Context, bail, ensure};
use ring::digest::{self, SHA256, SHA512};
use ring::signature::{self, UnparsedPublicKey, VerificationAlgorithm};
use x509_parser::prelude::{FromDer, X509Certificate};
use x509_parser::public_key::PublicKey;

use crate::sign::{BLOCK_MAGIC, Contents, END_LEN, END_MAGIC, V2_ID};

const V3_ID: u32 = 0xF053_68C0;
/// The block holds some certificates and signatures, and is padded to 4 KB.
const MAX_BLOCK: u64 = 16 << 20;
const MAX_CENTRAL: u64 = 256 << 20;

/// The SHA-256 of the certificate of the one who signed this APK.
///
/// RSA keys under 2048 bits can be broken with enough money and are not taken, except the one of
/// the certificate `short_key_of` (SHA-256 in hex): Android itself goes on trusting such a key, and
/// an app can hardly change it. A stranger's short key gets no such trust.
pub fn certificate<F: Read + Seek>(file: &mut F, short_key_of: &str) -> anyhow::Result<[u8; 32]> {
    let end_at = file
        .seek(SeekFrom::End(0))?
        .checked_sub(END_LEN)
        .context("too short for an APK")?;
    let mut end = vec![0; END_LEN as usize];
    read_at(file, end_at, &mut end)?;
    let central_len = u64::from(u32::from_le_bytes(end[12..16].try_into()?));
    let central_at = u64::from(u32::from_le_bytes(end[16..20].try_into()?));
    ensure!(
        end.starts_with(END_MAGIC)
            && end[20..] == [0, 0]
            && central_at + central_len == end_at
            && central_len <= MAX_CENTRAL,
        "the zip is not laid out as an APK has to be"
    );

    let mut foot = [0; 24];
    let foot_at = central_at.checked_sub(24).context("it is not signed")?;
    read_at(file, foot_at, &mut foot)?;
    ensure!(&foot[8..] == BLOCK_MAGIC, "it is not signed");
    let size = u64::from_le_bytes(foot[..8].try_into()?);
    ensure!((24..=MAX_BLOCK).contains(&size), "its signature is damaged");
    let block_at = central_at
        .checked_sub(size + 8)
        .context("its signature is damaged")?;
    let mut block = vec![0; size as usize + 8];
    read_at(file, block_at, &mut block)?;
    ensure!(block[..8] == foot[..8], "its signature is damaged");

    let signers = signers(&block[8..block.len() - 24])?;
    let signer = Signer::read(signers.0, signers.1)?;

    // The end record is digested as it was before the block moved the central directory.
    end[16..20].copy_from_slice(&u32::try_from(block_at)?.to_le_bytes());
    let digest = digest::digest(&SHA256, signer.certificate);
    let name: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let short = signer.rsa_bits.filter(|bits| *bits < 2048);
    if let Some(bits) = short.filter(|bits| *bits < 1024 || name != short_key_of) {
        bail!("its key is too short to be sure of: RSA with {bits} bits");
    }
    let mut known = 0;
    for (id, bytes) in &signer.signatures {
        let Some((algorithm, hash)) = algorithm(*id, &signer.key, short.is_some()) else {
            continue;
        };
        ensure!(
            UnparsedPublicKey::new(algorithm, &signer.key)
                .verify(signer.signed, bytes)
                .is_ok(),
            "its signature is wrong (algorithm {id:#06x}, {})",
            match signer.rsa_bits {
                Some(bits) => format!("RSA with {bits} bits"),
                None => format!("a key of {} bytes", signer.key.len()),
            }
        );
        let of_contents = signer.digests.iter().find(|(of, _)| of == id);
        let (_, of_contents) = of_contents.context("its signature is damaged")?;
        let mut contents = Contents::new(hash);
        file.rewind()?;
        contents.add(&mut (&mut *file).take(block_at))?;
        file.seek(SeekFrom::Start(central_at))?;
        contents.add(&mut (&mut *file).take(central_len))?;
        contents.add(&mut &end[..])?;
        ensure!(
            contents.finish()?.as_ref() == *of_contents,
            "it was changed after it was signed"
        );
        known += 1;
    }
    ensure!(
        known > 0,
        "it is signed in a way PhoeCord does not know: {}",
        signer
            .signatures
            .iter()
            .map(|(id, _)| format!("{id:#06x}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(digest.as_ref().try_into()?)
}

fn read_at<F: Read + Seek>(file: &mut F, at: u64, bytes: &mut [u8]) -> anyhow::Result<()> {
    file.seek(SeekFrom::Start(at))?;
    Ok(file.read_exact(bytes)?)
}

/// The signers of the scheme that counts, and whether it is v3.
fn signers(mut pairs: &[u8]) -> anyhow::Result<(&[u8], bool)> {
    let (mut v2, mut v3) = (None, None);
    while !pairs.is_empty() {
        let (length, rest) = pairs
            .split_first_chunk()
            .context("its signature is damaged")?;
        let length = usize::try_from(u64::from_le_bytes(*length))?;
        let (pair, rest) = rest
            .split_at_checked(length)
            .context("its signature is damaged")?;
        pairs = rest;
        let (id, value) = pair
            .split_first_chunk()
            .context("its signature is damaged")?;
        let place = match u32::from_le_bytes(*id) {
            V2_ID => &mut v2,
            V3_ID => &mut v3,
            _ => continue,
        };
        ensure!(place.is_none(), "it is signed twice");
        *place = Some(value);
    }
    match (v3, v2) {
        (Some(v3), _) => Ok((v3, true)),
        (None, Some(v2)) => Ok((v2, false)),
        (None, None) => bail!("it is not signed for a recent Android"),
    }
}

struct Signer<'a> {
    /// What the signatures are made over.
    signed: &'a [u8],
    /// The number of an algorithm, and what it made.
    signatures: Vec<(u32, &'a [u8])>,
    digests: Vec<(u32, &'a [u8])>,
    certificate: &'a [u8],
    /// The certificate's public key without its frame.
    key: Vec<u8>,
    rsa_bits: Option<usize>,
}

impl<'a> Signer<'a> {
    fn read(mut value: &'a [u8], v3: bool) -> anyhow::Result<Self> {
        let mut signers = item(&mut value)?;
        let mut signer = item(&mut signers)?;
        ensure!(
            signers.is_empty() && value.is_empty(),
            "it has more than one signer"
        );
        let signed = item(&mut signer)?;
        if v3 {
            // The Android versions it is for, which are in the signed part too.
            signer = signer.get(8..).context("its signature is damaged")?;
        }
        let signatures = by_algorithm(item(&mut signer)?)?;
        let public_key = item(&mut signer)?;

        let mut rest = signed;
        let digests = by_algorithm(item(&mut rest)?)?;
        // The first one is the signer's own.
        let certificate = item(&mut item(&mut rest)?)?;
        let Ok((_, parsed)) = X509Certificate::from_der(certificate) else {
            bail!("its certificate can't be read");
        };
        let subject = parsed.public_key();
        ensure!(
            subject.raw == public_key,
            "its certificate belongs to another key"
        );
        Ok(Self {
            signed,
            signatures,
            digests,
            certificate,
            key: subject.subject_public_key.data.to_vec(),
            rsa_bits: match subject.parsed() {
                Ok(PublicKey::RSA(key)) => Some(key.key_size()),
                _ => None,
            },
        })
    }
}

/// Takes one item with its length in front off `bytes`.
fn item<'a>(bytes: &mut &'a [u8]) -> anyhow::Result<&'a [u8]> {
    let (length, rest) = bytes
        .split_first_chunk()
        .context("its signature is damaged")?;
    let (item, rest) = rest
        .split_at_checked(u32::from_le_bytes(*length) as usize)
        .context("its signature is damaged")?;
    *bytes = rest;
    Ok(item)
}

fn by_algorithm(mut list: &[u8]) -> anyhow::Result<Vec<(u32, &[u8])>> {
    let mut found = Vec::new();
    while !list.is_empty() {
        let (id, mut bytes) = item(&mut list)?
            .split_first_chunk()
            .context("its signature is damaged")?;
        found.push((u32::from_le_bytes(*id), item(&mut bytes)?));
    }
    Ok(found)
}

/// How a signature with this number is checked, and the hash its digest of the contents is made
/// with.
fn algorithm(
    id: u32,
    key: &[u8],
    short: bool,
) -> Option<(
    &'static dyn VerificationAlgorithm,
    &'static digest::Algorithm,
)> {
    /// A point on P-384, not compressed; one on P-256 has 65 bytes.
    const P384: usize = 97;
    Some(match id {
        // Ring has no PSS for such keys.
        0x0103 if short => (
            &signature::RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY,
            &SHA256,
        ),
        0x0104 if short => (
            &signature::RSA_PKCS1_1024_8192_SHA512_FOR_LEGACY_USE_ONLY,
            &SHA512,
        ),
        0x0101 | 0x0102 if short => return None,
        0x0101 => (&signature::RSA_PSS_2048_8192_SHA256, &SHA256),
        0x0102 => (&signature::RSA_PSS_2048_8192_SHA512, &SHA512),
        0x0103 => (&signature::RSA_PKCS1_2048_8192_SHA256, &SHA256),
        0x0104 => (&signature::RSA_PKCS1_2048_8192_SHA512, &SHA512),
        0x0201 if key.len() == P384 => (&signature::ECDSA_P384_SHA256_ASN1, &SHA256),
        0x0201 => (&signature::ECDSA_P256_SHA256_ASN1, &SHA256),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Cursor;

    use getrandom::SysRng;
    use rsa::pkcs1::EncodeRsaPublicKey;
    use rsa::{Pkcs1v15Sign, PrivateKey};
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::fixtures::{self, Manifest};

    /// An RSA key that ring would not sign with.
    struct Short {
        key: PrivateKey,
        public: Vec<u8>,
    }

    impl Short {
        fn new(bits: usize) -> Self {
            let key = PrivateKey::new_unchecked(&mut SysRng, bits).unwrap();
            let public = key.to_public_key().to_pkcs1_der().unwrap();
            let public = public.as_bytes().to_vec();
            Self { key, public }
        }

        fn sign(&self, message: &[u8]) -> Vec<u8> {
            let hash = Sha256::digest(message);
            self.key.sign(Pkcs1v15Sign::new::<Sha256>(), &hash).unwrap()
        }
    }

    impl rcgen::PublicKeyData for Short {
        fn der_bytes(&self) -> &[u8] {
            &self.public
        }

        fn algorithm(&self) -> &'static rcgen::SignatureAlgorithm {
            &rcgen::PKCS_RSA_SHA256
        }
    }

    impl rcgen::SigningKey for Short {
        fn sign(&self, message: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
            Ok(self.sign(message))
        }
    }

    #[test]
    fn a_short_key_is_taken_only_of_the_one_certificate_that_is_known() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.apk");
        let about = Manifest {
            package: "com.discord".into(),
            split: None,
            version_code: 1,
            version_name: None,
        };
        for bits in [1024, 768] {
            let key = Short::new(bits);
            let params = rcgen::CertificateParams::default();
            let issued = params.self_signed(&key).unwrap();
            let spki = rcgen::PublicKeyData::subject_public_key_info(&key);
            fs::write(&path, fixtures::apk(&about, &[])).unwrap();
            let sign = |message: &[u8]| key.sign(message);
            fixtures::sign_with(&path, true, 0x0103, issued.der(), &spki, &sign);
            let whole = fs::read(&path).unwrap();
            let signer: [u8; 32] = Sha256::digest(issued.der()).into();
            let name: String = signer.iter().map(|b| format!("{b:02x}")).collect();

            let check = |bytes: &[u8], known: &str| {
                certificate(&mut Cursor::new(bytes), known).map_err(|e| e.to_string())
            };
            let error = check(&whole, crate::DISCORD_CERTIFICATE).unwrap_err();
            assert!(error.contains(&format!("{bits} bits")), "{error}");
            if bits < 1024 {
                assert!(check(&whole, &name).is_err());
                continue;
            }
            assert_eq!(check(&whole, &name), Ok(signer));
            // Trusted is the key, not any bytes that name it.
            let mut changed = whole.clone();
            changed[40] ^= 1;
            assert!(check(&changed, &name).is_err());
        }
    }
}
