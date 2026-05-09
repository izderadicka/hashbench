use digest::Digest;
use hashbench::{HashFn, STREAM_CHUNK};
use std::hint::black_box;

// Generic streaming hash for any RustCrypto Digest implementor (sha2, sha3, blake3...).
// Monomorphization gives each instantiation a dedicated, fully-inlined function —
// identical asm to a hand-written per-algorithm version.
fn hash_digest<D: Digest>(slice: &[u8], passes: u32) {
    let mut h = D::new();
    for _ in 0..passes {
        for chunk in slice.chunks(STREAM_CHUNK) {
            h.update(black_box(chunk));
        }
    }
    black_box(h.finalize());
}

// BLAKE3 with rayon = the "whole buffer in memory" use case (mmap, bulk hashers).
// Each pass feeds the full slice in one update_rayon call, giving rayon enough work to subdivide.
// Chunking into small streaming pieces makes per-call coordination overhead exceed the parallel benefit.
fn hash_blake3_par(slice: &[u8], passes: u32) {
    let mut h = blake3::Hasher::new();
    for _ in 0..passes {
        h.update_rayon(black_box(slice));
    }
    black_box(h.finalize());
}

const ALGOS: &[(&str, HashFn)] = &[
    ("SHA-256", hash_digest::<sha2::Sha256>),
    ("SHA-512", hash_digest::<sha2::Sha512>),
    ("SHA3-256", hash_digest::<sha3::Sha3_256>),
    ("SHA3-512", hash_digest::<sha3::Sha3_512>),
    ("BLAKE3 (1t)", hash_digest::<blake3::Hasher>),
    ("BLAKE3 (8t)", hash_blake3_par),
];

fn main() {
    hashbench::run_benchmark("Hash throughput", ALGOS);
}
