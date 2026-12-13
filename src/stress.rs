//! Threads de charge : calcul CPU (score) ou test d'intégrité mémoire (motifs écrits puis vérifiés).

use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

#[derive(Default)]
pub struct Stats {
    pub ops: AtomicU64,
    pub mem_bytes: AtomicU64,
    pub mem_errors: AtomicU64,
    pub crashed: AtomicU64,
    pub alloc_fail: AtomicBool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Result {
    pub ops: u64,
    pub mem_bytes: u64,
    pub mem_errors: u64,
    pub crashed: u64,
    pub alloc_fail: bool,
}

pub struct Workers {
    stop: Arc<AtomicBool>,
    stats: Arc<Stats>,
    handles: Vec<JoinHandle<()>>,
}

#[derive(Clone, Copy)]
pub enum Mode {
    Cpu,
    Mem { mb: usize },
}

pub fn start(n: usize, mode: Mode) -> Workers {
    let stop = Arc::new(AtomicBool::new(false));
    let stats = Arc::new(Stats::default());
    let handles = (0..n)
        .filter_map(|i| {
            let (stop, stats) = (stop.clone(), stats.clone());
            std::thread::Builder::new()
                .name(format!("charge-{i}"))
                .spawn(move || {
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match mode {
                        Mode::Cpu => cpu_loop(&stop, &stats),
                        Mode::Mem { mb } => mem_loop(mb, &stop, &stats),
                    }));
                    if r.is_err() {
                        stats.crashed.fetch_add(1, Ordering::Relaxed);
                    }
                })
                .ok()
        })
        .collect();
    Workers { stop, stats, handles }
}

impl Workers {
    pub fn stop(self) -> Result {
        self.stop.store(true, Ordering::Relaxed);
        for h in self.handles {
            let _ = h.join();
        }
        let s = &self.stats;
        Result {
            ops: s.ops.load(Ordering::Relaxed),
            mem_bytes: s.mem_bytes.load(Ordering::Relaxed),
            mem_errors: s.mem_errors.load(Ordering::Relaxed),
            crashed: s.crashed.load(Ordering::Relaxed),
            alloc_fail: s.alloc_fail.load(Ordering::Relaxed),
        }
    }
}

/// Charge mixte flottant + entier, découpée en lots pour rester réactive.
fn cpu_loop(stop: &AtomicBool, stats: &Stats) {
    let mut acc = 0.5f64;
    let mut h: u32 = 0x811c_9dc5;
    while !stop.load(Ordering::Relaxed) {
        for n in 0..200_000u32 {
            let nf = n as f64;
            acc = (acc * 1.000_001 + nf).sqrt() * acc.sin() + (nf * 0.001).cos();
            h = (h ^ n).wrapping_mul(16_777_619);
        }
        acc = black_box(acc);
        h = black_box(h);
        stats.ops.fetch_add(200_000, Ordering::Relaxed);
    }
    black_box((acc, h));
}

fn mem_loop(mb: usize, stop: &AtomicBool, stats: &Stats) {
    let len = mb * 1024 * 1024 / 4;
    let mut buf: Vec<u32> = Vec::new();
    if buf.try_reserve_exact(len).is_err() {
        stats.alloc_fail.store(true, Ordering::Relaxed);
        return;
    }
    buf.resize(len, 0);
    let patterns = [0x0000_0000u32, 0xFFFF_FFFF, 0xAAAA_AAAA, 0x5555_5555, 0x1234_5678];
    let mut pass: u32 = 0;
    let mut last = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let p = patterns[pass as usize % patterns.len()] ^ pass.wrapping_mul(2_654_435_761);
        for (i, x) in buf.iter_mut().enumerate() {
            *x = p ^ i as u32;
        }
        // Empêche le compilateur de déduire le contenu : la vérification relit vraiment la mémoire.
        black_box(&mut buf);
        let mut errors = 0u64;
        for (i, x) in buf.iter().enumerate() {
            if *x != p ^ i as u32 {
                errors += 1;
            }
        }
        if errors > 0 {
            stats.mem_errors.fetch_add(errors, Ordering::Relaxed);
        }
        stats.mem_bytes.fetch_add(len as u64 * 8, Ordering::Relaxed);
        pass = pass.wrapping_add(1);
        if last.elapsed().as_millis() > 500 {
            last = Instant::now();
        }
    }
}
