use criterion::{Criterion, criterion_group, criterion_main};
use reptile_gdal::{Options, init, run};
use std::sync::atomic::AtomicU8;
fn benchmark(c: &mut Criterion) {
    init();
    let Ok(input) = std::env::var("REPTILE_BENCH_INPUT") else {
        return;
    };
    let mut group = c.benchmark_group("PNG zoom 8-10");
    group.sample_size(10);
    for metatile in [1, 2, 4, 8] {
        let dir = tempfile::tempdir().unwrap();
        let o = Options {
            min_zoom: 8,
            max_zoom: 10,
            format: "png".into(),
            input: input.clone().into(),
            output: dir.path().join("tiles"),
            metatile,
            overwrite: true,
            ..Default::default()
        };
        group.bench_function(format!("meta-{metatile}"), |b| {
            b.iter(|| run(&o, &AtomicU8::new(0), |_| {}).unwrap())
        });
    }
}
criterion_group!(benches, benchmark);
criterion_main!(benches);
