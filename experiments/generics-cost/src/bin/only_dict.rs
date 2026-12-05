use generics_cost::collect;

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(200_000);
    let mut acc = 0u64;
    for k in 0..4 {
        acc ^= collect::full_dict(collect::kind_dict(k), n);
    }
    println!("{}", std::hint::black_box(acc));
}
