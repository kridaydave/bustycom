// kind = "pass"
// stdout = "18446744073709552000\n9223372036854776000\n18446744000000000000\n9223372000000000000\n4611686000000000000\n5 0 18446744000000000000\n9007199254740991 9007199254740992\n18000000000000000000 18000000000000000000 -9223372036854776000\n"
// exit = 0
//
// `u64 as f64`: the widening cast the hardware has no single instruction for.
// `cvtsi2sd` reads its source as a *signed* 64-bit value, so every `u64` at or
// above 2^63 came out negative — and the wide path that corrects it emitted half
// a lowering into a label it then never defined, which reached a user program as
// `BUSTY001: code generation for def … is not possible in this build (backend:
// native): undefined label main.L101`. A legal cast was an internal error.
//
// The wide path is now the only thing emitted: halve, convert, double, add the
// dropped bit, and narrow once at the end for an `f32` target (its arithmetic is
// in the double, so `(1u64 << 63) as f32` is not half the value).
//
// Every line is a value whose answer differs from its neighbour's: `u64::MAX`
// and 2^63 are the two halves of the sign boundary, `1u64 << 62` is the same
// number one bit under it and takes the small path, 2^53 is where an `f64`
// stops counting integers one at a time, and `i64::MIN` is the signed control
// that always worked.
// ---
fn main() {
    println!("{}", u64::MAX as f64);
    println!("{}", (1u64 << 63) as f64);
    println!("{}", u64::MAX as f32);
    println!("{}", (1u64 << 63) as f32);
    println!("{}", (1u64 << 62) as f32);
    println!("{} {} {}", 5u64 as f64, 0u64 as f64, u64::MAX as f32);
    println!("{} {}", (u64::MAX >> 11) as f64, 9_007_199_254_740_993u64 as f64);
    let big: u64 = 18_000_000_000_000_000_000;
    println!("{} {} {}", big as f64, big as f32, i64::MIN as f64);
}
