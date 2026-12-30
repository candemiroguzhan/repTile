//! Compare matching PNG pyramids including transparency.
use std::path::Path;
fn compare(dir: &Path, other: &Path, stats: &mut [u64; 5]) -> anyhow::Result<()> {
    for entry in dir.read_dir()? {
        let entry = entry?;
        let p = entry.path();
        let q = other.join(entry.file_name());
        if p.is_dir() {
            compare(&p, &q, stats)?;
        } else if p.extension().is_some_and(|x| x == "png") {
            let a = image::open(p)?.into_rgba8();
            let b = image::open(q)?.into_rgba8();
            anyhow::ensure!(a.dimensions() == b.dimensions());
            stats[0] += 1;
            for (i, (v, w)) in a.as_raw().iter().zip(b.as_raw()).enumerate() {
                let d = v.abs_diff(*w) as u64;
                if i % 4 == 3 {
                    stats[4] = stats[4].max(d)
                } else {
                    stats[1] += 1;
                    stats[2] += u64::from(d > 0);
                    stats[3] = stats[3].max(d);
                }
            }
        }
    }
    Ok(())
}
fn main() -> anyhow::Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    anyhow::ensure!(args.len() == 3, "Pass two PNG tile directories");
    let mut stats = [0; 5];
    compare(Path::new(&args[1]), Path::new(&args[2]), &mut stats)?;
    println!("Tiles, RGB samples, changed samples, max RGB delta, max alpha delta = {stats:?}");
    anyhow::ensure!(stats[0] > 0 && stats[3] <= 1 && stats[4] == 0);
    Ok(())
}
