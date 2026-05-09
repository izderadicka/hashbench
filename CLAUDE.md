# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Purpose

`hashbench` is a small CLI that benchmarks hashing throughput across modern hash algorithms. The canonical spec is [REQUIREMENTS.md](REQUIREMENTS.md) — read it before any design work. Summary of constraints baked in there:

- **Algorithms in scope:** SHA-256, SHA-512, SHA3-256, SHA3-512, BLAKE3.
- **Input sizes:** 1 KiB, 16 KiB, 1 MiB, 10 MiB, 100 MiB, 1 GiB.
- **Output:** a single comparison table of bytes/second per (algorithm, size), including mean **and** standard deviation (e.g. "1.42 ± 0.03 GB/s"). Layout — rows = algorithm, columns = size — is fine.
- **Parallelism:** use 8 cores **only** for algorithms that natively support it (in practice: BLAKE3 via its `rayon` feature). Do not parallelize serial algorithms.
- **Data:** generate in-memory; for sizes ≥ ~100 MiB, hash a smaller buffer (~100 MiB) repeatedly to reach the target rather than allocating 1 GiB.
- **Statistics:** repeat each (algorithm, size) measurement enough times to compute mean and standard deviation; report both. Reduce iteration count for the largest sizes (100 MiB, 1 GiB) so the run still finishes in reasonable wall-clock time.

## Strong preferences from the spec (read before suggesting changes)

These are explicit user constraints, not defaults — push back on yourself before violating them:

- **Use proven, performant crates** rather than rolling implementations: `sha2` for SHA-256/512, `sha3` for SHA3-256/512, `blake3` for BLAKE3.
- **No "special" or non-standard optimizations.** No SIMD hand-tuning, no custom memory tricks, no clever pipelining. Goal is "normal-use-case" numbers a typical user would see.
- **KISS.** Prefer one straightforward `main.rs` over module sprawl until size demands otherwise.
- For timing, prefer a hand-rolled loop using `std::time::Instant` plus simple mean/stddev math — it satisfies the statistics requirement while keeping output as a custom table. Criterion is *not* forbidden but tends to fight you when you want a single bespoke comparison table; reach for it only if the simple loop proves inadequate.

## Toolchain

[Cargo.toml](Cargo.toml) sets `edition = "2024"`, which requires **Rust 1.85+**. If a build fails on edition, run `rustup update stable`.

## Common commands

- `cargo run --release --bin hash` — run the **hash throughput** benchmark.
- `cargo run --release --bin hmac` — run the **MAC throughput** benchmark (HMAC-SHA-2, KMAC, BLAKE3 keyed).
- **Always use `--release`**; debug builds give meaningless throughput numbers.
- `cargo build --release` — build both binaries.
- `cargo test` / `cargo test <name>` — run all / a single test by name substring.
- `cargo clippy --all-targets -- -D warnings` — lint.
- `cargo fmt` — format.

## Current state

Layout:

```
src/
  lib.rs           # harness — Stats, fill_random, SCHEDULE, run_benchmark, print_table, HashFn type
  bin/
    hash.rs        # hash benchmark — defines hash_digest<D> and hash_blake3_par, owns ALGOS table
    hmac.rs        # MAC benchmark — defines hmac_digest<D>, kmac128/256, blake3_keyed_*, owns ALGOS table
```

[src/lib.rs](src/lib.rs) is the reusable harness: rayon pool init, 100 MiB master buffer, untimed warmup, N rounds of round-robin sampling (one sample per (algo × size) per round, with the buffer refilled with fresh SplitMix64 pseudo-random bytes between rounds), then `print_table`. Each binary supplies its own `ALGOS: &[(&str, HashFn)]` and calls `hashbench::run_benchmark(title, ALGOS)`. Adding a third benchmark = a new ~50-line file in `src/bin/`.

### Hash benchmark — [src/bin/hash.rs](src/bin/hash.rs)

Six rows: SHA-256, SHA-512, SHA3-256, SHA3-512, **BLAKE3 (1t)**, **BLAKE3 (8t)**. Two BLAKE3 rows on purpose — see "BLAKE3 design" below.

All five streaming entries instantiate the same generic `hash_digest::<D: digest::Digest>` — sha2, sha3, and `blake3::Hasher` all impl `digest = 0.11`'s `Digest` trait. **BLAKE3 needs the `traits-preview` Cargo feature** for that impl (not the `digest` feature, which only adds the dependency). Per blake3's own docs, the impl is "preview" because RustCrypto trait versions still churn. If you bump RustCrypto crate versions in the future, expect to re-align all of `digest`/`sha2`/`sha3`/`blake3` together.

All streaming functions use `Hasher::new() → update(&buf[..STREAM_CHUNK]) repeated → finalize()` with `STREAM_CHUNK = 1 MiB`.

### MAC benchmark — [src/bin/hmac.rs](src/bin/hmac.rs)

Six rows again: HMAC-SHA-256, HMAC-SHA-512, KMAC128, KMAC256, **BLAKE3 keyed (1t)**, **BLAKE3 keyed (8t)**. **Best MAC primitive per algorithm family**, not HMAC-everywhere:

- **SHA-2** → HMAC via `hmac` 0.13. Bound is `D: digest::block_api::EagerHash` (not `Digest + BlockSizeUser + Clone` as it was in hmac 0.12).
- **SHA-3** → KMAC via `sha3-kmac` 0.3 — SHA-3's *native* MAC (NIST SP 800-185), single-pass, faster than HMAC-SHA-3 at every size. KMAC isn't in RustCrypto's mainline `sha3` crate. Note `sha3-kmac` transitively pulls in `sha3 = 0.10`, so the dep tree has both 0.10 and 0.11 of `sha3` — fine, no source-level collision.
- **BLAKE3** → native `Hasher::new_keyed` / `keyed_hash` from the `blake3` crate. `blake3::keyed_hash(&KEY, slice)` is used for single-pass cases (faster than constructing a `Hasher` since it bypasses the struct entirely — though in practice the win is only ~30 ns per call, not the ~770 ns we initially estimated). Multi-pass (1 GiB) falls back to `Hasher::new_keyed → update → finalize`.

The `Mac` and `KeyInit` traits are **scoped local** to `hmac_digest`, not module-level imports. Reason: `blake3::Hasher` impls both `Digest` *and* `Mac` (via `traits-preview`), so module-level `use hmac::Mac` would make `.finalize()` ambiguous in the BLAKE3 functions below.

### BLAKE3 design

**BLAKE3 (8t) is deliberately different.** It calls `update_rayon(slice)` *once per pass over the slice*, with no internal chunking. Why: empirically, calling `update_rayon` on small streaming chunks (≤ a few MiB) is *slower* than serial `update` — per-call rayon coordination overhead exceeds the parallel speedup at chunks near the 128 KiB parallelism threshold. The two-row design represents two real callers: BLAKE3 (1t) = "I'm streaming data through a hasher," BLAKE3 (8t) = "I have a buffer in memory and want to hash it fast." If you ever consider unifying them, re-read this paragraph first.

The `SCHEDULE` table (in lib.rs) drives sizes / iteration counts. The 1 GiB column hashes the 100 MiB master buffer with `passes=10` inside a single hasher, producing a real 1 GiB digest (not ten 100 MiB digests). Inside the timed region: only `f(black_box(slice), passes)` repeated `reps` times. No allocation, no I/O, no clock reads, no dispatch.

Wall time on an 8-core machine: ~80 seconds per binary.

### Known noise

- BLAKE3 (8t) at 16 KiB shows ~0.27 GiB/s — much slower than BLAKE3 (1t) at the same size (~4.5 GiB/s). This is `update_rayon`'s below-parallelism-threshold path doing surprisingly poorly with very small inputs; not a harness bug. Don't try to "fix" it without re-reading the BLAKE3 (8t) design note above.
- BLAKE3 (8t) variance is 15-25% at the larger sizes — rayon work-stealing has inherent scheduling jitter. Re-running the binary twice and seeing means agree within ~1 stddev is the stability check.
