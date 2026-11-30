use std::hint::black_box;

#[inline(never)]
fn mix(mut x: u64, n: u64) -> u64 {
    for i in 0..n {
        x = x.wrapping_add(black_box(i).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 32;
    }
    x
}

fn main() {
    let a = mix(1, 40_000_000);
    let b = mix(a, 40_000_000);
    println!("{a:016x} {b:016x}");
}
