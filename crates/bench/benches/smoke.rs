//! Criterion smoke bench (M1-3): proves the bench harness compiles and runs.

use criterion::{Criterion, criterion_group, criterion_main};

fn smoke(c: &mut Criterion) {
    c.bench_function("skeleton_smoke", |b| b.iter(|| 1 + 1));
}

criterion_group!(benches, smoke);
criterion_main!(benches);
