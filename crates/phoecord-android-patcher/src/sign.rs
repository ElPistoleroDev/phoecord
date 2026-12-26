//! APK Signature Scheme v2, written from Android's description of it
//! (<https://source.android.com/docs/security/features/apksigning/v2>).
//!
//! Only v2. Android 9 and later all verify it, and never look at v1 when it is there, so v1 would
//! only add files to `META-INF`. What v3 adds is replacing the key later, which a key made for
//! one person's own copy does not need.
//!
//! The signature covers the whole file, so it comes last: it goes into a block of its own between
//! the entries and the central directory, and the end record is made to point past it.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use anyhow::{Context, ensure};
use ring::digest::{Context as Hasher, SHA256};

use crate::key::Pair;

const BLOCK_MAGIC: &[u8] = b"APK Sig Block 42";
const V2_ID: u32 = 0x7109_871A;
const CHUNK: usize = 1 << 20;

/// The end record without a comment, which is how `apk::rebuild` writes it.
const END_LEN: u64 = 22;
const END_MAGIC: &[u8] = b"PK\x05\x06";

/// Signs an APK that `apk::rebuild` wrote, in place.
pub fn sign(apk: &Path, pair: &Pair) -> anyhow::Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(apk)?;
    let end_at = file
        .metadata()?
        .len()
        .checked_sub(END_LEN)
        .context("too short for a zip")?;
    file.seek(SeekFrom::Start(end_at))?;
    let mut end = [0; END_LEN as usize];
    file.read_exact(&mut end)?;
    let central_len = u32::from_le_bytes(end[12..16].try_into()?);
    let central_at = u32::from_le_bytes(end[16..20].try_into()?);
    // Also false for zip64, whose real numbers are elsewhere: Android takes no such APK.
    ensure!(
        end.starts_with(END_MAGIC)
            && end[20..] == [0, 0]
            && u64::from(central_at) + u64::from(central_len) == end_at,
        "the zip is not laid out as an APK has to be"
    );

    file.seek(SeekFrom::Start(central_at.into()))?;
    let mut central = vec![0; central_len as usize];
    file.read_exact(&mut central)?;

    // The end record is digested as it was before the block moved the central directory.
    file.rewind()?;
    let mut chunks = Vec::new();
    digest_chunks(&mut (&mut file).take(central_at.into()), &mut chunks)?;
    digest_chunks(&mut &central[..], &mut chunks)?;
    digest_chunks(&mut &end[..], &mut chunks)?;
    let block = signing_block(&contents_digest(&chunks)?, pair)?;

    let moved = u64::from(central_at) + block.len() as u64;
    let moved = u32::try_from(moved).context("the APK is larger than 4 GB")?;
    end[16..20].copy_from_slice(&moved.to_le_bytes());
    write_tail(&mut file, central_at, &[&block, &central, &end])
}

fn write_tail(file: &mut File, at: u32, parts: &[&[u8]]) -> anyhow::Result<()> {
    file.seek(SeekFrom::Start(at.into()))?;
    for part in parts {
        file.write_all(part)?;
    }
    file.flush()?;
    Ok(())
}

/// Adds the digest of every 1 MB of one section. A chunk never spans two sections.
fn digest_chunks(section: &mut impl Read, digests: &mut Vec<[u8; 32]>) -> anyhow::Result<()> {
    let mut chunk = Vec::with_capacity(CHUNK);
    loop {
        chunk.clear();
        section.take(CHUNK as u64).read_to_end(&mut chunk)?;
        if chunk.is_empty() {
            return Ok(());
        }
        digests.push(sha256(&[&[0xA5], &length(chunk.len())?, &chunk])?);
    }
}

/// The one digest over those of all chunks.
fn contents_digest(chunks: &[[u8; 32]]) -> anyhow::Result<[u8; 32]> {
    sha256(&[&[0x5A], &length(chunks.len())?, chunks.as_flattened()])
}

fn sha256(parts: &[&[u8]]) -> anyhow::Result<[u8; 32]> {
    let mut hasher = Hasher::new(&SHA256);
    for part in parts {
        hasher.update(part);
    }
    Ok(hasher.finish().as_ref().try_into()?)
}

fn signing_block(digest: &[u8; 32], pair: &Pair) -> anyhow::Result<Vec<u8>> {
    let algorithm = pair.algorithm_id().to_le_bytes();
    // Lists of one item each: a list has its length before it, and so has every item.
    let one_of_algorithm =
        |bytes: &[u8]| prefixed(&[&prefixed(&[&algorithm, &prefixed(&[bytes])?])?]);
    let signed_data = [
        one_of_algorithm(digest)?,
        prefixed(&[&prefixed(&[pair.certificate()])?])?,
        // No additional attributes.
        prefixed(&[])?,
    ]
    .concat();
    let signer = prefixed(&[
        &prefixed(&[&signed_data])?,
        &one_of_algorithm(&pair.sign(&signed_data)?)?,
        &prefixed(&[pair.public_key()])?,
    ])?;
    let signers = prefixed(&[&signer])?;

    let pair_len = (signers.len() as u64 + 4).to_le_bytes();
    let block_len = (8 + 4 + signers.len() as u64 + 8 + BLOCK_MAGIC.len() as u64).to_le_bytes();
    Ok([
        &block_len[..],
        &pair_len,
        &V2_ID.to_le_bytes(),
        &signers,
        &block_len,
        BLOCK_MAGIC,
    ]
    .concat())
}

/// The parts one after another, with their length together in front.
fn prefixed(parts: &[&[u8]]) -> anyhow::Result<Vec<u8>> {
    let all = parts.concat();
    Ok([&length(all.len())?[..], &all].concat())
}

fn length(len: usize) -> anyhow::Result<[u8; 4]> {
    Ok(u32::try_from(len)
        .context("too long for a signature")?
        .to_le_bytes())
}
