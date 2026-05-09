use std::hint::black_box;
use std::time::Instant;

pub const KIB: usize = 1024;
pub const MIB: usize = 1024 * 1024;
pub const GIB_F: f64 = (1024 * 1024 * 1024) as f64;
pub const STREAM_CHUNK: usize = MIB;

pub type HashFn = fn(slice: &[u8], passes: u32);

// (label, slice_len_bytes, passes_per_hash, reps_per_sample, max_rounds)
//   bytes_per_logical_hash  = slice_len_bytes * passes_per_hash
//   bytes_per_timed_sample  = bytes_per_logical_hash * reps_per_sample  (~= 100 MiB target)
pub type ScheduleEntry = (&'static str, usize, u32, u32, u32);

pub const SCHEDULE: &[ScheduleEntry] = &[
    ("1 KiB", KIB, 1, 100_000, 10),
    ("16 KiB", 16 * KIB, 1, 6_400, 10),
    ("1 MiB", MIB, 1, 100, 10),
    ("10 MiB", 10 * MIB, 1, 10, 10),
    ("100 MiB", 100 * MIB, 1, 1, 10),
    // 1 GiB digest: stream the 100 MiB buffer into one Hasher 10 times.
    ("1 GiB", 100 * MIB, 10, 1, 5),
];

pub const N_ROUNDS: u32 = 10;

// SplitMix64. Shifts here are part of the published algorithm constants,
// not a code-style choice for size literals.
pub fn fill_random(buf: &mut [u8], seed: u64) {
    let mut s = seed;
    for chunk in buf.chunks_mut(8) {
        s = s.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^= z >> 31;
        let bytes = z.to_le_bytes();
        let n = chunk.len();
        chunk.copy_from_slice(&bytes[..n]);
    }
}

pub struct Stats {
    pub mean: f64,
    pub stddev: f64,
}

pub fn stats(xs: &[f64]) -> Stats {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    Stats {
        mean,
        stddev: var.sqrt(),
    }
}

pub fn run_benchmark(title: &str, algos: &[(&'static str, HashFn)]) {
    rayon::ThreadPoolBuilder::new()
        .num_threads(8)
        .build_global()
        .unwrap();

    let mut buf = vec![0u8; 100 * MIB];

    eprintln!("warming up...");
    fill_random(&mut buf, 0);
    for &(_, f) in algos {
        f(black_box(&buf[..MIB]), 1);
    }

    let mut results: Vec<Vec<Vec<f64>>> = vec![vec![Vec::new(); SCHEDULE.len()]; algos.len()];

    for round in 0..N_ROUNDS {
        eprintln!("round {}/{}", round + 1, N_ROUNDS);
        fill_random(&mut buf, round as u64 + 1);

        for (size_idx, &(_, slice_len, passes, reps, max_rounds)) in SCHEDULE.iter().enumerate() {
            if round >= max_rounds {
                continue;
            }
            let slice = &buf[..slice_len];

            for (algo_idx, &(_, f)) in algos.iter().enumerate() {
                let t0 = Instant::now();
                for _ in 0..reps {
                    f(black_box(slice), passes);
                }
                let dt = t0.elapsed().as_secs_f64();
                let bytes_total = (reps as u64) * (passes as u64) * (slice.len() as u64);
                results[algo_idx][size_idx].push(bytes_total as f64 / dt);
            }
        }
    }

    print_table(title, algos, &results);
}

fn print_table(title: &str, algos: &[(&'static str, HashFn)], results: &[Vec<Vec<f64>>]) {
    const ALGO_W: usize = 22;
    const CELL_W: usize = 16;

    println!();
    println!("{title} (GiB/s, mean ± stddev)");
    println!();

    print!("{:<width$}", "algorithm", width = ALGO_W);
    for &(label, _, _, _, _) in SCHEDULE {
        print!("{:>width$}", label, width = CELL_W);
    }
    println!();

    for (algo_idx, &(name, _)) in algos.iter().enumerate() {
        print!("{:<width$}", name, width = ALGO_W);
        for samples in &results[algo_idx] {
            let s = stats(samples);
            let cell = format!("{:.2} ± {:.2}", s.mean / GIB_F, s.stddev / GIB_F);
            print!("{:>width$}", cell, width = CELL_W);
        }
        println!();
    }
}
