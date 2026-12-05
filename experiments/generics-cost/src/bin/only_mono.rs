use generics_cost::collect;

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(200_000);
    let mut acc = 0u64;
    acc ^= collect::full_mono(&collect::SumKind, n);
    acc ^= collect::full_mono(&collect::XorKind, n);
    acc ^= collect::full_mono(&collect::FpKind, n);
    acc ^= collect::full_mono(&collect::RotKind, n);
    println!("{}", std::hint::black_box(acc));
}
