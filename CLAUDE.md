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

- `cargo run --release` — run the benchmark. **Always use `--release`**; debug builds give meaningless throughput numbers.
- `cargo build --release` — build only.
- `cargo test` / `cargo test <name>` — run all / a single test by name substring.
- `cargo clippy --all-targets -- -D warnings` — lint.
- `cargo fmt` — format.

## Current state

As of writing, [src/main.rs](src/main.rs) is still the `cargo new` stub and [Cargo.toml](Cargo.toml) has no dependencies. There is no architecture to describe yet — the next implementation step is wiring up the hashing crates listed above and writing the benchmark loop. Re-read this section before assuming structure exists.
