# hashbench

Throughput benchmark for modern cryptographic hashes (SHA-2, SHA-3, BLAKE3) and their MAC counterparts (HMAC-SHA-2, KMAC, native keyed BLAKE3). Built to answer the question *"what GiB/s will my program actually see when it hashes data of size X with algorithm Y?"* — using realistic streaming-API patterns and well-tuned RustCrypto / official BLAKE3 crates, with no exotic optimizations.

## Quick start

Requires Rust 1.85+ (edition 2024).

```sh
cargo run --release --bin hash    # hash throughput — ~80s
cargo run --release --bin hmac    # MAC throughput  — ~80s
```

`--release` is mandatory; debug builds give meaningless numbers.

## Layout

```
src/
  lib.rs           # harness — Stats, fill_random, SCHEDULE, run_benchmark, print_table
  bin/
    hash.rs        # hash benchmark, defines hash_digest<D> + hash_blake3_par
    hmac.rs        # MAC benchmark,  defines hmac_digest<D>, kmac128/256, blake3_keyed_*
```

## Design

### What we measure

For each (algorithm × size) cell:

- A **timed sample** = call the algorithm function `reps_per_sample` times in a tight loop, divide total bytes by elapsed time. Inside the timed region: nothing but the indirect call and `black_box`. No allocation, no I/O, no clock reads, no dispatch.
- `reps_per_sample` is picked per size so each timed sample processes ~100 MiB of work — keeps clock-resolution noise irrelevant at 1 KiB *and* keeps the 1 GiB column from running for hours.
- We collect 10 samples per cell (5 for the 1 GiB column to bound wall time) and report mean ± sample stddev in GiB/s.

### Round-robin sampling

A "round" is **one timed sample of every (size × algo)**. The program runs N rounds, refilling the master buffer with fresh SplitMix64 pseudo-random bytes between rounds. This spreads thermal / frequency-scaling drift evenly across cells (apples-to-apples between algorithms within a round), and the per-round refill defends against any compiler / cache shortcut that might exploit constant input.

### Streaming API

Every algorithm uses the realistic incremental pattern `Hasher::new() → update(chunk) → finalize()` with `STREAM_CHUNK = 1 MiB` — what a real caller would do reading data from a file or socket in I/O-block-sized pieces. The 1 GiB column is **one true 1 GiB digest** built from 10 update passes over the 100 MiB master buffer, not ten separate 100 MiB digests.


### BLAKE3: two rows on purpose

- **BLAKE3 (1t)** — streaming pattern, one thread. Represents *"I'm streaming data through a hasher."*
- **BLAKE3 (8t)** — Parallel pattern - using 8 threads `Hasher::new() → update_rayon(slice)` *once per pass over the slice*, no internal chunking. Represents *"I have a buffer in memory and want to hash it fast."*

We tried "8t with 1 MiB streaming chunks" and confirmed empirically it's *worse* than serial at every size up to 100 MiB — `rayon_core::join` from a non-worker thread costs tens of microseconds of cross-core coordination, which exceeds the parallel speedup at chunks near BLAKE3's 128 KiB internal parallelism threshold. The two-row design is the honest answer.

### MAC benchmark: best primitive per family

The MAC table is *not* HMAC-everywhere. It uses the canonical authenticated mode for each algorithm family:

| family    | MAC primitive             | crate              | why                                                              |
|-----------|--------------------------|--------------------|------------------------------------------------------------------|
| SHA-2     | HMAC-SHA-2               | `hmac` 0.13        | SHA-2 has no native keyed mode; HMAC is the standard.            |
| SHA-3     | KMAC128 / KMAC256        | `sha3-kmac` 0.3    | SHA-3's *native* MAC (NIST SP 800-185), single-pass.             |
| BLAKE3    | `keyed_hash` / `new_keyed` | `blake3`         | BLAKE3's spec includes keyed mode — same compression, new IV.    |

KMAC isn't shipped by RustCrypto's `sha3` mainline crate; `sha3-kmac` 0.3 is a third-party but well-formed implementation. It transitively pins `sha3 = 0.10`, so the dep tree has both 0.10 and 0.11 of `sha3` — fine, no source-level collision.

### Build profile

Standard release tweaks in `[profile.release]`: `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`. They didn't measurably move throughput (the indirect fn-pointer dispatch can't be devirtualized through LTO, and the per-byte hot loops are already in well-tuned crate code), but they're free perf hygiene worth shipping.

## Findings

Numbers below from a single run on Intel Core Ultra 7 265H (Arrow Lake, AVX2, SHA-NI; AVX-512 disabled by kernel) under WSL2 Linux. Re-runs reproduce within ~1 stddev per cell.

### Hash throughput (GiB/s, mean ± stddev)

| algorithm      |    1 KiB    |   16 KiB    |    1 MiB    |   10 MiB    |  100 MiB    |    1 GiB    |
|----------------|-------------|-------------|-------------|-------------|-------------|-------------|
| SHA-256        | 3.21 ± 0.29 | 3.35 ± 0.51 | 3.55 ± 0.32 | 3.04 ± 0.21 | 2.59 ± 0.11 | 2.26 ± 0.12 |
| SHA-512        | 0.65 ± 0.09 | 0.77 ± 0.05 | 0.69 ± 0.07 | 0.69 ± 0.11 | 0.81 ± 0.06 | 0.77 ± 0.07 |
| SHA3-256       | 0.44 ± 0.05 | 0.49 ± 0.02 | 0.42 ± 0.04 | 0.46 ± 0.05 | 0.48 ± 0.06 | 0.49 ± 0.02 |
| SHA3-512       | 0.25 ± 0.02 | 0.26 ± 0.01 | 0.25 ± 0.02 | 0.27 ± 0.01 | 0.26 ± 0.02 | 0.26 ± 0.01 |
| BLAKE3 (1t)    | 1.09 ± 0.08 | 4.81 ± 0.51 | 4.85 ± 0.89 | 4.42 ± 0.47 | 3.80 ± 0.29 | 3.88 ± 0.17 |
| BLAKE3 (8t)    | 1.04 ± 0.10 | 0.29 ± 0.04 | 1.82 ± 0.47 | 5.39 ± 1.37 |11.83 ± 2.72 |14.25 ± 2.90 |

### MAC throughput (GiB/s, mean ± stddev)

| algorithm           |    1 KiB    |   16 KiB    |    1 MiB    |   10 MiB    |  100 MiB    |    1 GiB    |
|---------------------|-------------|-------------|-------------|-------------|-------------|-------------|
| HMAC-SHA-256        | 2.47 ± 0.27 | 3.52 ± 0.32 | 3.49 ± 0.31 | 2.95 ± 0.28 | 2.36 ± 0.28 | 2.25 ± 0.16 |
| HMAC-SHA-512        | 0.49 ± 0.06 | 0.79 ± 0.04 | 0.66 ± 0.08 | 0.70 ± 0.11 | 0.74 ± 0.10 | 0.78 ± 0.03 |
| KMAC128             | 0.38 ± 0.03 | 0.67 ± 0.04 | 0.55 ± 0.06 | 0.62 ± 0.07 | 0.63 ± 0.09 | 0.65 ± 0.04 |
| KMAC256             | 0.36 ± 0.02 | 0.55 ± 0.02 | 0.45 ± 0.04 | 0.50 ± 0.06 | 0.52 ± 0.04 | 0.52 ± 0.03 |
| BLAKE3 keyed (1t)   | 1.13 ± 0.06 | 4.83 ± 0.60 | 4.91 ± 1.05 | 4.51 ± 0.59 | 3.80 ± 0.48 | 3.58 ± 0.38 |
| BLAKE3 keyed (8t)   | 1.10 ± 0.08 | 0.30 ± 0.04 | 1.69 ± 0.35 | 4.83 ± 0.92 |11.13 ± 1.96 |14.55 ± 2.37 |

### Interesting patterns

**SHA-NI hardware acceleration covers SHA-256 only.** The ~5× gap between SHA-256 (~3 GiB/s) and SHA-512 (~0.7 GiB/s) is hardware, not algorithm. Without acceleration, 64-bit SHA-512 would actually be roughly equal to or faster than SHA-256 on a 64-bit CPU (more bytes per round). Arrow Lake has SHA-512 instructions in silicon, but neither Linux feature flags nor the `sha2` crate currently expose them.

**BLAKE3 (1t) has a step at 1 K → 16 K that SHA-* don't.** From 0.99 → 4.5 GiB/s. The cause is `Hasher` struct construction cost (BLAKE3's Hasher is ~2 KiB — large enough to support inputs up to 2⁶⁴ bytes). For SHA-256, `Hasher::new()` initializes 8 IV words; per-call overhead is ~50-80 ns, barely visible. For BLAKE3, per-call overhead is closer to 700 ns — significant against the ~200 ns of pure 1 KiB hashing work, invisible against ~3.5 μs of 16 KiB hashing work.

**BLAKE3 (8t) at 16 KiB is the worst-case cell.** 0.27 GiB/s, *17× slower* than BLAKE3 (1t) at the same size. Mechanism: at 16 KiB = 16 internal chunks, BLAKE3's `compress_subtree_wide` recursion check `input ≤ simd_degree × CHUNK_LEN` fails (simd_degree = 8 on AVX2), forcing exactly one recursive split → one `rayon_core::join` call per hash → ~50 μs of futex-wake / cross-core synchronization cost from the main (non-worker) thread. Multiply by 6,400 reps per timed sample → coordination dwarfs the 22 ms of actual work. With AVX-512 enabled (simd_degree = 16), this cell would be a no-op SIMD batch and the slowdown would disappear.

**BLAKE3 (8t) only beats (1t) at ≥10 MiB.** Below that the rayon coordination cost exceeds the parallel benefit. By 100 MiB the parallel SIMD work fully amortizes coordination and 8t hits ~12 GiB/s — about 3× the serial rate.

**SHA-256 declines at 100 MiB → 1 GiB.** From 3.55 to 2.26 GiB/s. SHA-NI is fast enough (~3 GiB/s) to be slightly memory-bandwidth-bound once the working set leaves L3 cache (~24-30 MiB on this CPU class). SHA-512 and SHA-3 are slow enough per byte that they're never memory-bound, so they stay flat across all sizes.

**KMAC is 2× faster than HMAC-SHA3 would be.** KMAC256 throughput ≈ 2× SHA3-512 throughput in the hash table (0.52 vs 0.26 GiB/s at 100 MiB), exactly matching the rate calculation: cSHAKE256 absorbs 136 bytes per Keccak permutation versus SHA3-512's 72. Plus KMAC is single-pass; HMAC requires two hash invocations. Native MAC > wrapped MAC.

**HMAC-SHA-2 ≈ SHA-2 at large sizes.** HMAC's per-message overhead is ~3 extra block compressions (key padding + outer hash). Negligible per byte once the message is >> a block. At 1 KiB it's ~25% slowdown (HMAC-SHA-256 2.47 vs SHA-256 3.21); at 100 MiB the gap closes (2.36 vs 2.59).

**BLAKE3 keyed ≈ BLAKE3 unkeyed.** Keyed mode is the same compression with a different IV. The `keyed_hash` one-shot bypass of `Hasher::new()` saves only ~30 ns per call in practice (much less than the ~700 ns "Hasher setup" estimate from BLAKE3 (1t)'s small-size depression — meaning most of that depression is *not* Hasher allocation but something else, possibly cache cold-start on the CV stack).

## Reading the table honestly

Two ways to interpret each cell — both valid:

- **Per-byte hash speed** (steady-state cost of churning bytes) — read the **1 MiB / 10 MiB columns**. Setup cost is amortized to nothing; you see the algorithm's true streaming throughput.
- **Throughput of a program that hashes lots of small messages** (HMAC of short tokens, content-addressed cache lookups for small blobs) — read the **1 KiB / 16 KiB columns**. The setup-per-message cost the table includes is exactly the cost a real caller would pay.

The small-size numbers are *not* a measurement artifact — they're an honest answer to "what will my program see for messages this size." Only inappropriate if you're trying to extract a per-byte rate.

## Spec-driven constraints

This implementation deliberately follows ["normal use case"](REQUIREMENTS.md) constraints — no SIMD hand-tuning, no exotic memory tricks, no clever pipelining beyond what the underlying crates already do at their default settings. The point is to report what a typical caller using `cargo add sha2 sha3 blake3 hmac` would see, not what's possible with hand-tuned assembly.

## Hardware caveats

- **AVX-512** is disabled on this Arrow Lake P-core / WSL2 setup. With AVX-512, BLAKE3's `simd_degree` would be 16 instead of 8 — the 16 KiB no-recursion fast path would kick in and BLAKE3 (8t) at 16 KiB would no longer be pessimal.
- **WSL2 memory bandwidth** is somewhat lower than native Linux on the same hardware. The SHA-256 large-size decline may be steeper here than on native.
- **Power profile / thermal state** affects all rows uniformly via the round-robin sampling, but the absolute numbers depend on whether the machine is plugged in / cool / busy.
