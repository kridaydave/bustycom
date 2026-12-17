// kind = "pass"
// stdout = "0 f64 0\n0 f32 0\n1 f64 8000000000000000\n1 f32 80000000\n2 f64 3fb999999999999a\n2 f32 3dcccccd\n3 f64 3fc999999999999a\n3 f32 3e4ccccd\n4 f64 3fd3333333333333\n4 f32 3e99999a\n5 f64 3ff8000000000000\n5 f32 3fc00000\n6 f64 4202a05f20000000\n6 f32 501502f9\n7 f64 7e8\n7 f32 0\n8 f64 1\n8 f32 0\n9 f64 10000000000000\n9 f32 0\n10 f64 7fefffffffffffff\n10 f32 7f800000\n11 f64 4340000000000000\n11 f32 5a000000\n12 f64 43f0000000000000\n12 f32 5f800000\n13 f64 3fb999999999999a\n13 f32 3dcccccd\n14 f64 1\n14 f32 0\n15 f64 7ff0000000000000\n15 f32 7f800000\n16 f64 7ff0000000000000\n16 f32 7f800000\n17 f64 0\n17 f32 0\n18 f64 4340000000000000\n18 f32 5a000000\n19 f64 47efffffe0000000\n19 f32 7f7fffff\n20 f64 47efffffe54daff8\n20 f32 7f7fffff\n21 f64 36a0000000000000\n21 f32 1\n22 f64 366244ce242c5561\n22 f32 0\n23 f64 48078287f49c4a1d\n23 f32 7f800000\n24 f64 7ff0000000000000\n24 f32 7f800000\n25 f64 fff0000000000000\n25 f32 ff800000\n26 f64 7ff8000000000000\n26 f32 7fc00000\n"
// exit = 0
//
// `str::parse` into a float is correctly rounded: the text names a decimal
// number exactly, and the answer is the nearest `f64`/`f32` to it, ties to even.
// A mantissa divided by a power of ten in a float is wrong in the last bit and
// wrong by more for a long text, so the last bit is what this case reads: every
// line is `to_bits()` of the answer, which is the value itself and nothing the
// printer can round a second time.
//
// The set is the one a wrong-last-bit answer shows up in. `0.1`, `0.2` and `0.3`
// are not representable at all; `5e-324` is the smallest subnormal and
// `2.4703282292062328e-324` the first text that rounds up to it; the two
// `9007199254740992.5`/`9007199254740993` lines are the integer boundary past
// `2^53`, where a tie must round to the even neighbour; `1e400` is past the
// range and answers infinity where `1e-400` answers zero; and `inf`/`NaN` are
// the words rustc reads as those two values rather than refusing.
//
// Both widths are here because their rounding and their range differ: `1e39` is
// a finite `f64` and an infinite `f32`, and `1e-46` underflows one but not the
// other.
//
// Expected text was taken from rustc 1.99.0 parsing the same text.
// ---
fn main() {
    let cases = [
        "0", "-0", "0.1", "0.2", "0.3", "1.5", "1e10", "1e-320", "5e-324",
        "2.2250738585072014e-308", "1.7976931348623157e308", "9007199254740993",
        "18446744073709551616", "0.1000000000000000055511151231257827",
        "2.4703282292062328e-324", "1.7976931348623159e308", "1e400", "1e-400",
        "9007199254740992.5", "3.4028234663852886e38", "3.4028235e38",
        "1.401298464324817e-45", "1e-46", "1e39", "inf", "-inf", "NaN",
    ];
    let mut i: usize = 0;
    while i < cases.len() {
        let s = cases[i];
        match s.parse::<f64>() {
            Ok(v) => println!("{} f64 {:x}", i, v.to_bits()),
            Err(e) => println!("{} f64 err {}", i, e),
        }
        match s.parse::<f32>() {
            Ok(v) => println!("{} f32 {:x}", i, v.to_bits()),
            Err(e) => println!("{} f32 err {}", i, e),
        }
        i += 1;
    }
}
