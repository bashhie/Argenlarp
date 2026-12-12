"""Compare preserved allocator implementations without modifying their sources."""
from __future__ import annotations

import argparse
import hashlib
import json
import statistics
import subprocess
from pathlib import Path


PAGE_SOURCE = "crates/larp-gpu/src/heaps/pages.rs"
DRIVER = r'''
#![allow(dead_code)]
const STEP: u64 = 64 << 10;
mod bitmap;
mod sorted_vec;
mod deque;
mod word;
use std::{hint::black_box, time::Instant};
trait Allocator {
    fn new(bytes: u64) -> Self;
    fn first(&self, bytes: u64) -> Option<u64>;
    fn take(&mut self, at: u64, bytes: u64);
    fn give(&mut self, at: u64, bytes: u64);
    fn bytes(&self) -> u64;
    fn metadata(&self) -> usize;
}
macro_rules! adapter {
    ($module:ident) => {
        impl Allocator for $module::Pages {
            fn new(bytes: u64) -> Self { Self::new(bytes) }
            fn first(&self, bytes: u64) -> Option<u64> { self.first(bytes) }
            fn take(&mut self, at: u64, bytes: u64) { self.take(at, bytes) }
            fn give(&mut self, at: u64, bytes: u64) { self.give(at, bytes) }
            fn bytes(&self) -> u64 { self.bytes() }
            fn metadata(&self) -> usize { self.metadata_bytes() }
        }
    };
}
adapter!(bitmap);
adapter!(sorted_vec);
adapter!(deque);
adapter!(word);

fn fragmented<A: Allocator>(count: usize) -> A {
    let mut pages = A::new(count as u64 * STEP);
    let tail = count.min(129);
    // For the 1024/2048-page heaps, occupy evens through count-130.
    // The final free run starts at count-129 and has exactly 129 pages.
    for at in (0..count - tail).step_by(2) { pages.take(at as u64 * STEP, STEP); }
    pages
}

fn trial<A: Allocator>(count: usize, workload: &str, operations: usize) -> u128 {
    let mut pages = fragmented::<A>(count);
    let need = workload.split('-').nth(1).and_then(|s| s.parse::<u64>().ok()).unwrap_or(1);
    let bytes = need * STEP;
    let expected = if need == 1 && count > 129 { STEP } else { count.saturating_sub(129) as u64 * STEP };
    let mut held = Vec::with_capacity(count);
    let mut seed = 0x5eeda11u64;
    let mut total = 0;
    if workload.starts_with("return") {
        pages = A::new(count as u64 * STEP);
        let mut order: Vec<_> = (0..count).step_by(2).collect();
        if workload == "return-reverse" { order.reverse(); }
        if workload == "return-shuffle" {
            for i in (1..order.len()).rev() {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                order.swap(i, seed as usize % (i + 1));
            }
        }
        for &at in &order { pages.take(at as u64 * STEP, STEP); }
        for _ in 0..operations.div_ceil(order.len()) {
            let began = Instant::now();
            for &at in &order { pages.give(black_box(at as u64 * STEP), STEP); }
            total += began.elapsed().as_nanos();
            assert_eq!(pages.bytes(), count as u64 * STEP);
            for &at in &order { pages.take(at as u64 * STEP, STEP); }
        }
    } else {
        if workload.starts_with("search-") || workload.starts_with("cycle-") {
            assert_eq!(pages.first(bytes), Some(expected), "invalid benchmark setup");
        } else {
            pages = A::new(count as u64 * STEP);
        }
        let began = Instant::now();
        for _ in 0..operations {
            if workload.starts_with("search-") {
                assert_eq!(black_box(&pages).first(black_box(bytes)), Some(expected));
            } else if workload.starts_with("cycle-") {
                let at = black_box(&pages).first(black_box(bytes)).unwrap();
                assert_eq!(at, expected);
                pages.take(at, bytes);
                pages.give(at, bytes);
            } else {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                if !held.is_empty() && seed % 3 == 0 {
                    let (at, len) = held.swap_remove((seed >> 16) as usize % held.len());
                    pages.give(at, len);
                } else {
                    let len = (1 + (seed >> 32) % 129) * STEP;
                    if let Some(at) = pages.first(black_box(len)) {
                        pages.take(at, len);
                        held.push((at, len));
                    }
                }
            }
        }
        total = began.elapsed().as_nanos();
    }
    black_box((&held, &pages));
    total
}

fn main() {
    let arms = ["bitmap", "sorted_vec", "deque", "word"];
    for count in [64usize, 1024, 2048] {
        let metadata = [bitmap::Pages::new(count as u64 * STEP).metadata(),
            sorted_vec::Pages::new(count as u64 * STEP).metadata(),
            deque::Pages::new(count as u64 * STEP).metadata(),
            word::Pages::new(count as u64 * STEP).metadata()];
        println!("{{\"kind\":\"metadata\",\"pages\":{count},\"heap_bytes\":{metadata:?}}}");
        for workload in ["search-1", "search-16", "search-64", "cycle-1", "cycle-16", "cycle-64",
            "return-forward", "return-reverse", "return-shuffle", "mixed", "churn"] {
            let operations: usize = if workload == "churn" { 500_000 } else { 4096 };
            let actual_operations = if workload.starts_with("return") {
                operations.div_ceil(count.div_ceil(2)) * count.div_ceil(2)
            } else { operations };
            for round in 0..33 {
                for offset in 0..4 {
                    let arm = (round + offset) % 4;
                    let ns = match arm {
                        0 => trial::<bitmap::Pages>(count, workload, operations),
                        1 => trial::<sorted_vec::Pages>(count, workload, operations),
                        2 => trial::<deque::Pages>(count, workload, operations),
                        _ => trial::<word::Pages>(count, workload, operations),
                    };
                    println!("{{\"kind\":\"sample\",\"pages\":{count},\"workload\":\"{workload}\",\"arm\":\"{}\",\"round\":{round},\"operations\":{actual_operations},\"ns\":{ns}}}", arms[arm]);
                }
            }
        }
    }
}
'''


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def compare(runtime: Path, deque: Path, output: Path) -> None:
    output.mkdir(parents=True, exist_ok=False)
    records = []
    for arm, revision in [("bitmap", "40c02bbe"), ("sorted_vec", "826ab7f"), ("word", "5dc694b")]:
        data = subprocess.check_output(["git", "-C", str(runtime), "show", f"{revision}:{PAGE_SOURCE}"])
        commit = subprocess.check_output(["git", "-C", str(runtime), "rev-parse", revision], text=True).strip()
        records.append((arm, data, commit))
    records.append(("deque", (deque / PAGE_SOURCE).read_bytes(), "preserved uncommitted VecDeque follow-up"))
    manifest = []
    for arm, data, revision in records:
        (output / f"{arm}-original.rs").write_bytes(data)
        production = data.split(b"#[cfg(test)]", 1)[0]
        field = "runs.capacity() * std::mem::size_of::<Run>()" if arm in {"sorted_vec", "deque"} else "words.len() * 8"
        production += f"\nimpl Pages {{ pub(super) fn metadata_bytes(&self) -> usize {{ self.{field} }} }}\n".encode()
        (output / f"{arm}.rs").write_bytes(production)
        manifest.append(dict(arm=arm, revision=revision, original_sha256=sha(data), measured_sha256=sha(production)))
    (output / "driver.rs").write_text(DRIVER, encoding="utf-8")
    compiler = subprocess.check_output(["rustc", "-vV"], text=True)
    command = ["rustc", "--edition=2024", "-O", "-C", "target-cpu=x86-64-v3", str(output / "driver.rs"), "-o", str(output / "compare.exe")]
    (output / "inputs.json").write_text(json.dumps(dict(arms=manifest, compiler=compiler, command=command,
        driver_sha256=sha(DRIVER.encode()), scope="Synthetic allocator CPU operations; no gameplay performance claim"), indent=2) + "\n")
    subprocess.run(command, check=True)
    with (output / "samples.jsonl").open("xb") as log:
        subprocess.run([str(output / "compare.exe")], stdout=log, stderr=subprocess.STDOUT, check=True)
    groups = {}
    for line in (output / "samples.jsonl").read_text().splitlines():
        sample = json.loads(line)
        if sample["kind"] == "sample" and sample["round"] != 0:
            groups.setdefault((sample["pages"], sample["workload"], sample["arm"]), []).append(sample["ns"] / sample["operations"])
    summary = []
    for (pages, workload, arm), values in sorted(groups.items()):
        values.sort()
        summary.append(dict(pages=pages, workload=workload, arm=arm, samples=len(values),
            p50_ns=statistics.median(values), p95_ns=values[int((len(values)-1)*.95)],
            p99_ns=values[int((len(values)-1)*.99)], max_ns=max(values),
            mean_ns=statistics.mean(values), stdev_ns=statistics.stdev(values)))
    (output / "summary.json").write_text(json.dumps(dict(status="TESTED", percentile_scope="Amortized per-operation time across batches, not individual operation latency", results=summary), indent=2) + "\n")
    print(json.dumps(dict(status="TESTED", measurements=len(summary), output=str(output))))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", required=True, type=Path)
    parser.add_argument("--deque", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    compare(args.runtime.resolve(), args.deque.resolve(), args.output.resolve())
