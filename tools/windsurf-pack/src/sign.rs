//! APK Signature Scheme v2 (Android 7+), with an ECDSA P-256 key made on first use.
//!
//! The key stays in %APPDATA%\WindSurf: APKs made later for the same game are signed
//! with it too, so they install as updates and keep the game's saves.

use crate::zip;
use anyhow::{Context, Result};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::{DecodePrivateKey, EncodePublicKey};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const SIGNATURE_ECDSA_WITH_SHA256: u32 = 0x0201;
const APK_SIGNATURE_SCHEME_V2_BLOCK_ID: u32 = 0x7109_871a;
const CHUNK: usize = 1 << 20;

pub struct Key {
    signing: SigningKey,
    cert_der: Vec<u8>,
}

pub fn key_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir())
        .join("WindSurf")
}

impl Key {
    /// Loads the key from `dir`, or makes one.
    pub fn load_or_create(dir: &Path) -> Result<Self> {
        let key_path = dir.join("pack-key.pk8");
        let cert_path = dir.join("pack-cert.der");
        if !key_path.is_file() || !cert_path.is_file() {
            fs::create_dir_all(dir)?;
            let kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
            let mut params = rcgen::CertificateParams::new(Vec::<String>::new())?;
            params.distinguished_name = rcgen::DistinguishedName::new();
            params.distinguished_name.push(rcgen::DnType::CommonName, "WindSurf game pack");
            params.not_before = rcgen::date_time_ymd(2020, 1, 1);
            params.not_after = rcgen::date_time_ymd(2075, 1, 1);
            let cert = params.self_signed(&kp)?;
            fs::write(&key_path, kp.serialize_der())?;
            fs::write(&cert_path, cert.der())?;
        }
        let signing = SigningKey::from_pkcs8_der(&fs::read(&key_path)?)
            .map_err(|e| anyhow::anyhow!("{}: {e}", key_path.display()))?;
        Ok(Self { signing, cert_der: fs::read(&cert_path)? })
    }

    pub fn certificate_sha256(&self) -> String {
        Sha256::digest(&self.cert_der).iter().map(|b| format!("{b:02x}")).collect()
    }
}

fn lp(v: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(4 + v.len());
    o.extend_from_slice(&(v.len() as u32).to_le_bytes());
    o.extend_from_slice(v);
    o
}

/// Merkle-style digest of the APK: 1 MiB chunks of the three sections.
fn apk_digest(f: &mut fs::File, entries_end: u64, cd: &[u8], eocd: &[u8], progress: &mut dyn FnMut(f32)) -> Result<Vec<u8>> {
    let mut chunk_digests = Vec::new();
    let mut count = 0u32;
    let mut add = |data: &[u8], digests: &mut Vec<u8>| {
        let mut h = Sha256::new();
        h.update([0xa5]);
        h.update((data.len() as u32).to_le_bytes());
        h.update(data);
        digests.extend_from_slice(&h.finalize());
        count += 1;
    };

    f.seek(SeekFrom::Start(0))?;
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    while done < entries_end {
        let n = ((entries_end - done) as usize).min(CHUNK);
        f.read_exact(&mut buf[..n])?;
        add(&buf[..n], &mut chunk_digests);
        done += n as u64;
        progress(done as f32 / entries_end as f32);
    }
    for part in cd.chunks(CHUNK) {
        add(part, &mut chunk_digests);
    }
    add(eocd, &mut chunk_digests);

    let mut top = Sha256::new();
    top.update([0x5a]);
    top.update(count.to_le_bytes());
    top.update(&chunk_digests);
    Ok(top.finalize().to_vec())
}

/// Signs the ZIP left by [zip::Writer::finish]: appends the signing block, the central
/// directory and the end record.
pub fn sign(mut z: zip::Finished, key: &Key, progress: &mut dyn FnMut(f32)) -> Result<()> {
    // while digesting, the end record points at the signing block
    let eocd_for_digest = zip::eocd(z.count, z.central_directory.len() as u64, z.entries_end)?;
    let digest = apk_digest(&mut z.file, z.entries_end, &z.central_directory, &eocd_for_digest, progress)?;

    let mut digests = Vec::new();
    digests.extend_from_slice(&SIGNATURE_ECDSA_WITH_SHA256.to_le_bytes());
    digests.extend_from_slice(&lp(&digest));
    let mut signed_data = Vec::new();
    signed_data.extend_from_slice(&lp(&lp(&digests)));
    signed_data.extend_from_slice(&lp(&lp(&key.cert_der)));
    signed_data.extend_from_slice(&lp(&[])); // additional attributes

    let signature: Signature = key.signing.sign(&signed_data);
    let mut sig = Vec::new();
    sig.extend_from_slice(&SIGNATURE_ECDSA_WITH_SHA256.to_le_bytes());
    sig.extend_from_slice(&lp(signature.to_der().as_bytes()));
    let public_key = key.signing.verifying_key().to_public_key_der().context("public key")?;

    let mut signer = Vec::new();
    signer.extend_from_slice(&lp(&signed_data));
    signer.extend_from_slice(&lp(&lp(&sig)));
    signer.extend_from_slice(&lp(public_key.as_bytes()));
    let v2 = lp(&lp(&signer));

    // APK Signing Block: size, (length, id, value) pairs, size, magic
    let pair_len = 4 + v2.len() as u64;
    let block_size = 8 + pair_len + 8 + 16;
    let mut block = Vec::with_capacity(8 + block_size as usize);
    block.extend_from_slice(&block_size.to_le_bytes());
    block.extend_from_slice(&pair_len.to_le_bytes());
    block.extend_from_slice(&APK_SIGNATURE_SCHEME_V2_BLOCK_ID.to_le_bytes());
    block.extend_from_slice(&v2);
    block.extend_from_slice(&block_size.to_le_bytes());
    block.extend_from_slice(b"APK Sig Block 42");

    let cd_offset = z.entries_end + block.len() as u64;
    let eocd = zip::eocd(z.count, z.central_directory.len() as u64, cd_offset)?;
    z.file.seek(SeekFrom::Start(z.entries_end))?;
    z.file.write_all(&block)?;
    z.file.write_all(&z.central_directory)?;
    z.file.write_all(&eocd)?;
    let end = z.file.stream_position()?;
    z.file.set_len(end)?;
    z.file.sync_all()?;
    Ok(())
}
