use digest::block_api::EagerHash;
use hashbench::{HashFn, STREAM_CHUNK};
use sha3_kmac::{Kmac128, Kmac256};
use std::hint::black_box;

const KEY: [u8; 32] = [0x42; 32];
const KMAC_CUSTOMIZATION: &[u8] = b"";

// HMAC for any Digest-implementing algo. Bound is `EagerHash` per hmac 0.13's `Hmac<D: EagerHash>`.
// Mac/KeyInit imports are scoped local to this fn so they don't cause method-resolution ambiguity
// in the BLAKE3 functions below (BLAKE3's Hasher impls both Digest and Mac via traits-preview).
fn hmac_digest<D: EagerHash>(slice: &[u8], passes: u32) {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac = Hmac::<D>::new_from_slice(&KEY).expect("HMAC accepts any key length");
    for _ in 0..passes {
        for chunk in slice.chunks(STREAM_CHUNK) {
            mac.update(black_box(chunk));
        }
    }
    black_box(mac.finalize());
}

// KMAC128 / KMAC256 — SHA-3's native MAC (NIST SP 800-185).
// sha3-kmac doesn't go through the digest::Mac trait; bare new/update/finalize_into.
fn kmac128(slice: &[u8], passes: u32) {
    let mut mac = Kmac128::new(&KEY, KMAC_CUSTOMIZATION).expect("any-length key");
    for _ in 0..passes {
        for chunk in slice.chunks(STREAM_CHUNK) {
            mac.update(black_box(chunk));
        }
    }
    let mut out = [0u8; 32];
    mac.finalize_into(&mut out);
    black_box(out);
}

fn kmac256(slice: &[u8], passes: u32) {
    let mut mac = Kmac256::new(&KEY, KMAC_CUSTOMIZATION).expect("any-length key");
    for _ in 0..passes {
        for chunk in slice.chunks(STREAM_CHUNK) {
            mac.update(black_box(chunk));
        }
    }
    let mut out = [0u8; 64];
    mac.finalize_into(&mut out);
    black_box(out);
}

// BLAKE3 keyed: optimal one-shot for single-pass (1 KiB ... 100 MiB);
// Hasher fallback for multi-pass (1 GiB).
fn blake3_keyed_serial(slice: &[u8], passes: u32) {
    if passes == 1 {
        black_box(blake3::keyed_hash(&KEY, black_box(slice)));
    } else {
        let mut h = blake3::Hasher::new_keyed(&KEY);
        for _ in 0..passes {
            for chunk in slice.chunks(STREAM_CHUNK) {
                h.update(black_box(chunk));
            }
        }
        black_box(h.finalize());
    }
}

// No keyed_hash_rayon exists, so always use Hasher + update_rayon.
fn blake3_keyed_par(slice: &[u8], passes: u32) {
    let mut h = blake3::Hasher::new_keyed(&KEY);
    for _ in 0..passes {
        h.update_rayon(black_box(slice));
    }
    black_box(h.finalize());
}

const ALGOS: &[(&str, HashFn)] = &[
    ("HMAC-SHA-256", hmac_digest::<sha2::Sha256>),
    ("HMAC-SHA-512", hmac_digest::<sha2::Sha512>),
    ("KMAC128", kmac128),
    ("KMAC256", kmac256),
    ("BLAKE3 keyed (1t)", blake3_keyed_serial),
    ("BLAKE3 keyed (8t)", blake3_keyed_par),
];

fn main() {
    hashbench::run_benchmark("MAC throughput", ALGOS);
}
