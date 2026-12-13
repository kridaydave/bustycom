// kind = "pass"
// stdout = "1.5\ntrue\n"
// exit = 0
//
// `{:x?}` and `{:X?}` on a float and a `bool`: the hex hint is not a rendering for
// either, so rustc prints their `Debug` — `1.5` and `true` — and this build now
// reaches the same leaves for a spec'd placeholder as for `{:?}`. These two lines
// were refused by name until the flags reached the leaves; the `char` that shared
// their file is still refused (`fmt/debug_hex_refused.rs`), because a `char` has no
// `Debug` here at all rather than a `Debug` that ignores a radix.
// ---
fn main() {
    println!("{:x?}", 1.5f64);
    println!("{:X?}", true);
}
