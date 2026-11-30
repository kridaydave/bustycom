use rustc_mid::data::{parse_pairs, summarize, top_n, Record};
use rustc_mid::{run_all, Body, Particle, Vec3};

fn main() {
    let (value, count) = run_all(256);
    let particles: Vec<Particle> = (0..128)
        .map(|i| Particle {
            p: Vec3::new(i as f64, (i * 3) as f64, (i * 7) as f64),
            v: Vec3::splat(0.25),
            m: 1.0 + i as f64 * 0.01,
        })
        .collect();
    let energy: f64 = particles.iter().map(|p| p.kinetic_energy()).sum();

    let records: Vec<Record> = (0..512)
        .map(|i| Record::new(i, &format!("record-{i:03}"), (i as f64 * 0.017).sin()))
        .collect();
    let summary = summarize(&records);
    let top = top_n(&records, 5);
    let parsed = parse_pairs("alpha=1\nbeta=2.5\nname=\"demo\"\nok=true\nnone=null").unwrap();
    let json = records[0].to_value().to_json();

    println!("value={value:.6} count={count}");
    println!("energy={energy:.6} particles={}", particles.len());
    println!("summary={summary:?} top={}", top.len());
    println!("parsed_keys={} depth={}", parsed.len(), records[0].to_value().depth());
    println!("json_len={} first={json}", json.len());
}
