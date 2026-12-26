//! The key a phone knows this computer by, and the odd form ADB sends its public half in.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use getrandom::SysRng;
use rsa::PrivateKey;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rsa::traits::PublicKeyParts;
use sha1::Sha1;

/// 2048 bits, the only size phones take.
const WORDS: usize = 64;
type Number = [u32; WORDS];

pub struct Key(PrivateKey);

impl Key {
    pub fn open_or_make(path: &Path) -> io::Result<Self> {
        // One that can't be used is replaced: nothing is lost but the phone's permission.
        if let Ok(bytes) = fs::read(path)
            && let Ok(key) = PrivateKey::from_pkcs8_der(&bytes)
            && key.size() == WORDS * 4
        {
            return Ok(Self(key));
        }
        let key = PrivateKey::new(&mut SysRng, WORDS * 32).map_err(io::Error::other)?;
        let bytes = key.to_pkcs8_der().map_err(io::Error::other)?;
        let dir = path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir)?;
        // Only its owner can read it (on Windows by the folder it is in).
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(bytes.as_bytes())?;
        file.persist(path)?;
        Ok(Self(key))
    }

    /// Signs the 20 bytes the phone sent, which stand for a SHA-1 hash.
    pub fn sign(&self, token: &[u8]) -> io::Result<Vec<u8>> {
        self.0
            .pkcs1v15_sign_prehash::<Sha1>(token)
            .map_err(io::Error::other)
    }

    /// What the phone gets to keep: the key in base64, and a name it shows nowhere important.
    pub fn public(&self) -> Vec<u8> {
        let mut n: Number = [0; WORDS];
        for (word, bytes) in n.iter_mut().zip(self.0.n_bytes().rchunks(4)) {
            *word = bytes.iter().fold(0, |word, b| word << 8 | u32::from(*b));
        }
        let exponent = self
            .0
            .e_bytes()
            .iter()
            .fold(0, |word: u32, b| word << 8 | u32::from(*b));

        let mut bytes = Vec::new();
        let mut put = |word: u32| bytes.extend_from_slice(&word.to_le_bytes());
        put(WORDS as u32);
        put(minus_inverse(n[0]));
        n.iter().for_each(|word| put(*word));
        square_of_r(&n).iter().for_each(|word| put(*word));
        put(exponent);

        let mut text = STANDARD.encode(bytes);
        text.push_str(" phoecord@computer\0");
        text.into_bytes()
    }
}

/// `-1 / n` modulo 2^32, for an odd `n`.
fn minus_inverse(n: u32) -> u32 {
    // Every round doubles the number of right bits; `n` itself has three.
    let inverse = (0..4).fold(n, |x, _| {
        x.wrapping_mul(2u32.wrapping_sub(n.wrapping_mul(x)))
    });
    inverse.wrapping_neg()
}

/// `(2^2048)^2` modulo `n`, whose highest bit is set.
fn square_of_r(n: &Number) -> Number {
    // 2^2048 - n, then doubled 2048 times.
    let mut value = subtract(&[0; WORDS], n);
    for _ in 0..WORDS * 32 {
        let over = value[WORDS - 1] >> 31 == 1;
        for i in (0..WORDS).rev() {
            let below = if i == 0 { 0 } else { value[i - 1] >> 31 };
            value[i] = value[i] << 1 | below;
        }
        if over || !value.iter().rev().lt(n.iter().rev()) {
            value = subtract(&value, n);
        }
    }
    value
}

/// Modulo 2^2048.
fn subtract(a: &Number, b: &Number) -> Number {
    let mut result = [0; WORDS];
    let mut borrow = false;
    for i in 0..WORDS {
        let (first, one) = a[i].overflowing_sub(b[i]);
        let (second, two) = first.overflowing_sub(u32::from(borrow));
        result[i] = second;
        borrow = one || two;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_and_signs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new").join("key");
        let key = Key::open_or_make(&path).unwrap();
        let again = Key::open_or_make(&path).unwrap();
        assert_eq!(key.public(), again.public());
        let token = [7; 20];
        key.0
            .to_public_key()
            .pkcs1v15_verify_prehash::<Sha1>(&token, &again.sign(&token).unwrap())
            .unwrap();
        fs::write(&path, "broken").unwrap();
        assert_ne!(Key::open_or_make(&path).unwrap().public(), key.public());
    }

    #[test]
    fn the_public_half_has_adbs_form() {
        let dir = tempfile::tempdir().unwrap();
        let key = Key::open_or_make(&dir.path().join("key")).unwrap();
        let text = key.public();
        let end = text.iter().position(|b| *b == b' ').unwrap();
        assert_eq!(text[end..], *b" phoecord@computer\0");
        let bytes = STANDARD.decode(&text[..end]).unwrap();
        assert_eq!(bytes.len(), 4 + 4 + 256 + 256 + 4);
        assert_eq!(bytes[..4], 64u32.to_le_bytes());
        assert_eq!(bytes[520..], 65537u32.to_le_bytes());
        let mut n = bytes[8..264].to_vec();
        n.reverse();
        assert_eq!(n, *key.0.n_bytes());
    }

    #[test]
    fn the_numbers_for_montgomery_are_right() {
        for n in [1u32, 3, 0x1234_5679, u32::MAX] {
            assert_eq!(n.wrapping_mul(minus_inverse(n)), u32::MAX);
        }
        // With n = 2^2048 - k, 2^4096 modulo n is k squared.
        let mut k = [0; WORDS];
        k[0] = 0x10001;
        let n = subtract(&[0; WORDS], &k);
        let mut square = [0; WORDS];
        (square[0], square[1]) = (0x0002_0001, 1);
        assert_eq!(square_of_r(&n), square);
    }
}
