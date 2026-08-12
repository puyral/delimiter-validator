use std::io;
use std::path::Path;

use criterion::{criterion_group, criterion_main, Criterion};
use scheme_validator::scan::{read_all, read_all_memmem};
use scheme_validator::Config;

fn sink() -> io::Sink {
    io::sink()
}

fn config() -> Config {    Config {
        open: "(".into(),
        close: ")".into(),
        file: None,
        line_comments: vec![";".into()],
        comments: vec![("#|".into(), "|#".into())],
        nested_comments: false,
        use_memmem: false,
        start_line: None,
        end_line: None,
        verbose: false,
    }
}

/// Build a large input sampled from the real Scheme libraries in
/// cryptovampire, repeated until it reaches `target` bytes.
fn build_input(target: usize) -> Vec<u8> {
    let seed_path = Path::new(
        "/home/simon/ccsa/cryptovampire/crates/indistinguishability/scheme/libs/function.scm",
    );
    let seed = std::fs::read(seed_path).expect("read seed scheme file");
    let mut out = Vec::with_capacity(target);
    let mut repeat = 0usize;
    while out.len() < target {
        out.extend_from_slice(const_format(repeat, &seed).as_slice());
        repeat += 1;
    }
    out.truncate(target * 2);
    out
}

/// Repeat the seed, wrapped so each copy starts at depth 0 and with a marker
/// comment, to keep the input varied and realistic.
fn const_format(repeat: usize, seed: &[u8]) -> Vec<u8> {
    let header = format!("; copy #{repeat}\n(define (fn-{repeat} x)\n");
    let footer = b")\n\n".to_vec();
    let mut v = Vec::with_capacity(header.len() + seed.len() + footer.len());
    v.extend_from_slice(header.as_bytes());
    v.extend_from_slice(seed);
    v.extend_from_slice(&footer);
    v
}

fn bench_scanners(c: &mut Criterion) {
    let cfg = config();
    let input = build_input(8 * 1024 * 1024);
    let mut group = c.benchmark_group("scan_bytes");
    group.throughput(criterion::Throughput::Bytes(input.len() as u64));
    group.bench_function("baseline_byte_by_byte", |b| {
        b.iter(|| read_all(criterion::black_box(&input), &cfg, &mut sink()))
    });
    group.bench_function("memmem", |b| {
        b.iter(|| read_all_memmem(criterion::black_box(&input), &cfg, &mut sink()))
    });
    group.finish();

    let mut g2 = c.benchmark_group("scan_over_comment_dense");
    g2.throughput(criterion::Throughput::Bytes(input.len() as u64));
    let mut dense = input.clone();
    dense.extend_from_slice(b"#| begin a big nested block #| ");
    for _ in 0..20_000 {
        dense.extend_from_slice(b"xxxx some comment content |# more ");
    }
    dense.extend_from_slice(b"|# |#");
    g2.bench_function("baseline_byte_by_byte", |b| {
        b.iter(|| read_all(criterion::black_box(&dense), &cfg, &mut sink()))
    });
    g2.bench_function("memmem", |b| {
        b.iter(|| read_all_memmem(criterion::black_box(&dense), &cfg, &mut sink()))
    });
    g2.finish();
}

criterion_group!(benches, bench_scanners);
criterion_main!(benches);
