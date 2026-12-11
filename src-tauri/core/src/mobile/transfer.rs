//! Local Wi-Fi transfer protocol (core level).
//!
//! This module defines the *data* of a phone-to-desktop transfer —
//! pairing tokens, the transfer manifest, the chunk plan, and the QR
//! payload — but performs NO networking. There is no socket server, no
//! HTTP handler and no mDNS discovery here; the transport that moves
//! the bytes is PENDING-DEVICE-VERIFICATION (see
//! `docs/ANDROID_ARCHITECTURE.md` §5). The Android shell and a future
//! desktop receiver will use these types to agree on what is being
//! sent and to verify what arrived.
//!
//! Security notes:
//! - A pairing token is short-lived ([`DEFAULT_TOKEN_TTL_SECS`]) and
//!   single-use. It is a *pairing* token, not a cryptographic secret:
//!   the real transport MUST run over TLS (or an equivalent
//!   authenticated channel) before this is used with untrusted networks.
//! - Every manifest file carries a SHA-256 hash; the receiver verifies
//!   each file against it ([`TransferManifest::verify_against`]) and
//!   must refuse to import a file whose hash does not match.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Pairing tokens live 5 minutes.
pub const DEFAULT_TOKEN_TTL_SECS: u64 = 300;

/// Default chunk size for transfers (64 KiB).
pub const DEFAULT_CHUNK_SIZE: usize = 64 * 1024;

/// Current protocol version, carried in the QR payload.
pub const QR_PROTOCOL_VERSION: u8 = 1;

// ---------------------------------------------------------------------------
// SHA-256 (pure Rust; the core adds no crates).
//
// Standard FIPS 180-4 implementation. Verified against the known
// vectors in the unit tests below.
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 digest of `data`, as 32 bytes.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate().take(16) {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// SHA-256 digest of `data`, as lowercase hex.
pub fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------------------
// Pairing tokens
// ---------------------------------------------------------------------------

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(0);

fn random_token_bytes() -> [u8; 16] {
    // Best effort OS randomness: read exactly 16 bytes (never
    // `fs::read`, which would read /dev/urandom until EOF — i.e.
    // forever). Falls back to a time/counter mix so token generation
    // never fails on a platform without /dev/urandom.
    // (Android always has /dev/urandom.)
    use std::io::Read;
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let mut out = [0u8; 16];
        if f.read_exact(&mut out).is_ok() {
            return out;
        }
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut seed = now ^ (std::process::id() as u128) << 64 ^ (n as u128) << 32;
    // xorshift128-style mix (FNV-1a seeding is enough for a fallback).
    let mut out = [0u8; 16];
    for byte in out.iter_mut() {
        seed ^= seed >> 12;
        seed ^= seed << 25;
        seed ^= seed >> 27;
        *byte = (seed.wrapping_mul(0x2545F4914F6CDD1D) >> 64) as u8;
    }
    out
}

/// A short-lived, single-use pairing token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingToken {
    /// 32 lowercase hex chars (128 bits).
    pub token: String,
    /// Unix seconds when the token was created.
    pub created_at_unix: u64,
    /// Seconds after creation the token expires.
    pub expires_after_secs: u64,
    /// True once the token has been consumed.
    pub used: bool,
}

/// Generate a fresh pairing token valid from `now_unix`.
pub fn generate_pairing_token(now_unix: u64) -> PairingToken {
    let bytes = random_token_bytes();
    PairingToken {
        token: bytes.iter().map(|b| format!("{b:02x}")).collect(),
        created_at_unix: now_unix,
        expires_after_secs: DEFAULT_TOKEN_TTL_SECS,
        used: false,
    }
}

impl PairingToken {
    /// True when the token has not been used and `now_unix` is before
    /// its expiry.
    pub fn is_valid(&self, now_unix: u64) -> bool {
        !self.used && now_unix < self.created_at_unix.saturating_add(self.expires_after_secs)
    }

    /// Consume the token. Fails when it is expired or already used;
    /// a failed consume never marks the token used.
    pub fn consume(&mut self, now_unix: u64) -> Result<(), String> {
        if self.used {
            return Err("pairing token has already been used".to_string());
        }
        if !self.is_valid(now_unix) {
            return Err("pairing token has expired".to_string());
        }
        self.used = true;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Transfer manifest
// ---------------------------------------------------------------------------

/// One file in a transfer, identified by name, size and SHA-256 hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    pub name: String,
    pub size_bytes: u64,
    /// Lowercase hex SHA-256 of the file's exact bytes.
    pub sha256_hex: String,
}

/// The agreed file list of one transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferManifest {
    pub id: String,
    pub files: Vec<ManifestFile>,
    pub created_at_unix: u64,
}

impl TransferManifest {
    /// Build a manifest from `(name, bytes)` pairs, hashing each file.
    pub fn from_files(id: &str, files: &[(&str, &[u8])], created_at_unix: u64) -> Self {
        TransferManifest {
            id: id.to_string(),
            files: files
                .iter()
                .map(|(name, bytes)| ManifestFile {
                    name: (*name).to_string(),
                    size_bytes: bytes.len() as u64,
                    sha256_hex: sha256_hex(bytes),
                })
                .collect(),
            created_at_unix,
        }
    }

    /// Total bytes of all files.
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size_bytes).sum()
    }

    /// Verify received files against the manifest: every manifest file
    /// must be present exactly once, with matching size and SHA-256
    /// hash, and no extra files may be present. Fails on the first
    /// mismatch, naming the file.
    pub fn verify_against(&self, received: &[(&str, &[u8])]) -> Result<(), String> {
        if received.len() != self.files.len() {
            return Err(format!(
                "transfer has {} files, manifest expects {}",
                received.len(),
                self.files.len()
            ));
        }
        // Duplicate manifest names would let an extra received file
        // hide behind the repeated entry (CORE-27 confirmed).
        let mut manifest_names: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for expected in &self.files {
            if !manifest_names.insert(expected.name.as_str()) {
                return Err(format!("duplicate file in manifest: {:?}", expected.name));
            }
        }
        let mut seen: HashMap<&str, &[u8]> = HashMap::new();
        for (name, bytes) in received {
            if !manifest_names.contains(name) {
                return Err(format!("unexpected file in transfer: {name:?}"));
            }
            if seen.insert(*name, *bytes).is_some() {
                return Err(format!("duplicate file in transfer: {name:?}"));
            }
        }
        for expected in &self.files {
            let Some(bytes) = seen.get(expected.name.as_str()) else {
                return Err(format!("missing file in transfer: {:?}", expected.name));
            };
            if bytes.len() as u64 != expected.size_bytes {
                return Err(format!(
                    "file {:?} is {} bytes, manifest expects {}",
                    expected.name,
                    bytes.len(),
                    expected.size_bytes
                ));
            }
            let actual = sha256_hex(bytes);
            if actual != expected.sha256_hex {
                return Err(format!(
                    "file {:?} hash mismatch: got {actual}, manifest expects {}",
                    expected.name, expected.sha256_hex
                ));
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Chunked transfer plan
// ---------------------------------------------------------------------------

/// One chunk of a file: `index` counts from 0, `offset`/`len` are byte
/// positions in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkRange {
    pub index: u32,
    pub offset: u64,
    pub len: u64,
}

/// Split a file of `file_size` bytes into chunks of at most
/// `chunk_size` bytes, in order. An empty file has no chunks.
/// `chunk_size` must be > 0.
pub fn plan_chunks(file_size: u64, chunk_size: usize) -> Result<Vec<ChunkRange>, String> {
    if chunk_size == 0 {
        return Err("chunk size must be > 0".to_string());
    }
    let chunk_size = chunk_size as u64;
    let mut chunks = Vec::new();
    let mut offset = 0u64;
    let mut index = 0u32;
    while offset < file_size {
        let len = (file_size - offset).min(chunk_size);
        chunks.push(ChunkRange { index, offset, len });
        offset += len;
        index += 1;
    }
    Ok(chunks)
}

/// Byte offset a receiver should resume from: the offset of the first
/// chunk it has NOT received, or `file_size` when every chunk arrived.
/// `received` holds the indices of chunks already stored.
pub fn resume_offset(file_size: u64, chunk_size: usize, received: &[u32]) -> Result<u64, String> {
    let chunks = plan_chunks(file_size, chunk_size)?;
    for chunk in &chunks {
        if !received.contains(&chunk.index) {
            return Ok(chunk.offset);
        }
    }
    Ok(file_size)
}

// ---------------------------------------------------------------------------
// QR payload
// ---------------------------------------------------------------------------

/// The decoded contents of the QR code shown on the sending device.
///
/// Wire format (documented here so the desktop receiver and the phone
/// can never drift apart):
/// ```text
/// weavon://transfer?v=1&host=<host>&port=<port>&token=<32-hex>&manifest=<id>&files=<n>&bytes=<total>
/// ```
/// `host` is a literal IP address or hostname (no URL-encoding; the
/// characters `&`, `=`, `?`, `#` and whitespace are forbidden in it).
/// `token` is the pairing token, `manifest` the manifest id, `files`
/// the file count and `bytes` the total byte count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrPayload {
    pub host: String,
    pub port: u16,
    pub token: String,
    pub manifest_id: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

/// Encode a QR payload string for the given transfer.
pub fn encode_qr_payload(
    host: &str,
    port: u16,
    token: &str,
    manifest: &TransferManifest,
) -> Result<String, String> {
    if host.is_empty()
        || host
            .chars()
            .any(|c| "&=?#".contains(c) || c.is_whitespace())
    {
        return Err(format!("invalid host for QR payload: {host:?}"));
    }
    if port == 0 {
        return Err("port must be > 0 for QR payload".to_string());
    }
    if token.len() != 32 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("pairing token must be 32 hex chars for QR payload".to_string());
    }
    Ok(format!(
        "weavon://transfer?v={QR_PROTOCOL_VERSION}&host={host}&port={port}&token={token}&manifest={}&files={}&bytes={}",
        manifest.id,
        manifest.files.len(),
        manifest.total_bytes()
    ))
}

/// Decode a QR payload string. Rejects anything that is not exactly
/// the documented `weavon://transfer?v=1&…` format.
pub fn decode_qr_payload(s: &str) -> Result<QrPayload, String> {
    let rest = s
        .strip_prefix("weavon://transfer?")
        .ok_or_else(|| "QR payload must start with weavon://transfer?".to_string())?;
    let mut host: Option<String> = None;
    let mut port: Option<u16> = None;
    let mut token: Option<String> = None;
    let mut manifest_id: Option<String> = None;
    let mut file_count: Option<usize> = None;
    let mut total_bytes: Option<u64> = None;
    let mut version_seen = false;
    for pair in rest.split('&') {
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("malformed QR parameter: {pair:?}"))?;
        if value.is_empty() {
            return Err(format!("QR parameter {key:?} has an empty value"));
        }
        match key {
            "v" => {
                let v: u8 = value
                    .parse()
                    .map_err(|_| format!("unsupported QR protocol version: {value:?}"))?;
                if v != QR_PROTOCOL_VERSION {
                    return Err(format!("unsupported QR protocol version: {value:?}"));
                }
                version_seen = true;
            }
            "host" => host = Some(value.to_string()),
            "port" => {
                port = Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid QR port: {value:?}"))?,
                )
            }
            "token" => token = Some(value.to_string()),
            "manifest" => manifest_id = Some(value.to_string()),
            "files" => {
                file_count = Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid QR file count: {value:?}"))?,
                )
            }
            "bytes" => {
                total_bytes = Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid QR byte count: {value:?}"))?,
                )
            }
            _ => return Err(format!("unknown QR parameter: {key:?}")),
        }
    }
    if !version_seen {
        return Err("QR payload is missing the v parameter".to_string());
    }
    let token = token.ok_or_else(|| "QR payload is missing the token".to_string())?;
    if token.len() != 32 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("QR token must be 32 hex chars".to_string());
    }
    Ok(QrPayload {
        host: host.ok_or_else(|| "QR payload is missing the host".to_string())?,
        port: port.ok_or_else(|| "QR payload is missing the port".to_string())?,
        token,
        manifest_id: manifest_id
            .ok_or_else(|| "QR payload is missing the manifest id".to_string())?,
        file_count: file_count.ok_or_else(|| "QR payload is missing the file count".to_string())?,
        total_bytes: total_bytes
            .ok_or_else(|| "QR payload is missing the byte count".to_string())?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Multi-block input (56+ bytes forces a second block).
        assert_eq!(sha256_hex(&vec![b'a'; 1000]).len(), 64);
    }

    #[test]
    fn pairing_token_lifecycle() {
        let now = 1_700_000_000u64;
        let mut token = generate_pairing_token(now);
        assert_eq!(token.token.len(), 32);
        assert!(token.token.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(token.is_valid(now));
        assert!(token.is_valid(now + DEFAULT_TOKEN_TTL_SECS - 1));
        assert!(!token.is_valid(now + DEFAULT_TOKEN_TTL_SECS));
        assert!(token.consume(now).is_ok());
        assert!(!token.is_valid(now));
        assert!(token.consume(now).is_err(), "single-use must hold");
    }

    #[test]
    fn expired_token_cannot_be_consumed() {
        let mut token = generate_pairing_token(1000);
        assert!(token.consume(1000 + DEFAULT_TOKEN_TTL_SECS).is_err());
        assert!(!token.used, "failed consume must not mark the token used");
    }

    #[test]
    fn two_generated_tokens_differ() {
        let a = generate_pairing_token(1_700_000_000);
        let b = generate_pairing_token(1_700_000_000);
        assert_ne!(a.token, b.token);
    }

    #[test]
    fn manifest_hash_verification() {
        let manifest = TransferManifest::from_files(
            "m-1",
            &[("a.md", b"# A\n".as_slice()), ("b.md", b"# B\n".as_slice())],
            1_700_000_000,
        );
        assert_eq!(manifest.total_bytes(), 8);
        assert!(
            manifest
                .verify_against(&[("a.md", b"# A\n".as_slice()), ("b.md", b"# B\n".as_slice())])
                .is_ok()
        );
        // Tampered content (same length, different bytes → hash check fires).
        let err = manifest
            .verify_against(&[("a.md", b"# X\n".as_slice()), ("b.md", b"# B\n".as_slice())])
            .unwrap_err();
        assert!(err.contains("hash mismatch"), "{err}");
        // Wrong size is caught before the hash is even computed.
        let err = manifest
            .verify_against(&[
                ("a.md", b"# A\n\n".as_slice()),
                ("b.md", b"# B\n".as_slice()),
            ])
            .unwrap_err();
        assert!(err.contains("bytes"), "{err}");
        // Missing file.
        assert!(
            manifest
                .verify_against(&[("a.md", b"# A\n".as_slice())])
                .is_err()
        );
        // Extra file.
        assert!(
            manifest
                .verify_against(&[
                    ("a.md", b"# A\n".as_slice()),
                    ("b.md", b"# B\n".as_slice()),
                    ("c.md", b"# C\n".as_slice())
                ])
                .is_err()
        );
    }

    #[test]
    fn chunk_plan_and_resume() {
        let chunks = plan_chunks(150_000, 64 * 1024).unwrap();
        assert_eq!(chunks.len(), 3);
        assert_eq!(
            chunks[0],
            ChunkRange {
                index: 0,
                offset: 0,
                len: 65536
            }
        );
        assert_eq!(
            chunks[2],
            ChunkRange {
                index: 2,
                offset: 131072,
                len: 18928
            }
        );
        assert!(plan_chunks(0, 64 * 1024).unwrap().is_empty());
        assert!(plan_chunks(10, 0).is_err());
        // Resume: chunks 0 received, 1 missing → resume at chunk 1's offset.
        assert_eq!(resume_offset(150_000, 64 * 1024, &[0]).unwrap(), 65536);
        assert_eq!(
            resume_offset(150_000, 64 * 1024, &[0, 1, 2]).unwrap(),
            150_000
        );
        assert_eq!(resume_offset(150_000, 64 * 1024, &[]).unwrap(), 0);
    }

    #[test]
    fn qr_payload_round_trip() {
        let manifest =
            TransferManifest::from_files("m-9", &[("a.md", b"hello".as_slice())], 1_700_000_000);
        let token = generate_pairing_token(1_700_000_000);
        let encoded = encode_qr_payload("192.168.1.5", 48231, &token.token, &manifest).unwrap();
        assert_eq!(
            encoded,
            format!(
                "weavon://transfer?v=1&host=192.168.1.5&port=48231&token={}&manifest=m-9&files=1&bytes=5",
                token.token
            )
        );
        let decoded = decode_qr_payload(&encoded).unwrap();
        assert_eq!(decoded.host, "192.168.1.5");
        assert_eq!(decoded.port, 48231);
        assert_eq!(decoded.token, token.token);
        assert_eq!(decoded.manifest_id, "m-9");
        assert_eq!(decoded.file_count, 1);
        assert_eq!(decoded.total_bytes, 5);
    }

    #[test]
    fn qr_payload_rejects_bad_input() {
        assert!(decode_qr_payload("https://example.com").is_err());
        assert!(decode_qr_payload("weavon://transfer?v=2&host=h&port=1&token=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa&manifest=m&files=1&bytes=1").is_err());
        assert!(
            decode_qr_payload(
                "weavon://transfer?v=1&host=h&port=1&token=short&manifest=m&files=1&bytes=1"
            )
            .is_err()
        );
        assert!(decode_qr_payload("weavon://transfer?v=1&host=h&port=1&token=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa&manifest=m&files=1").is_err());
        let manifest =
            TransferManifest::from_files("m", &[("a.md", b"x".as_slice())], 1_700_000_000);
        assert!(
            encode_qr_payload("bad host", 1, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &manifest)
                .is_err()
        );
        assert!(encode_qr_payload("h", 0, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &manifest).is_err());
    }
}
