// kind = "pass"
// stdout = "42 -7 18446744073709551615 255\n-9223372036854775808\ntrue x 1.5\n2 50\n"
// exit = 0
//
// `ToString` on a scalar: `42.to_string()` is rustc's blanket `impl<T: Display + ?Sized>
// ToString for T` over `impl Display for i32`, and this build has neither impl — the
// format machinery writes an integer, a float, a `bool` and a `char` from their bits, so
// the call is the same sink `format!("{}", 42)` fills. `u64::MAX` and `i64::MIN` are in
// the row because a sign or a digit that is dropped by a width mistake shows there and
// nowhere else; the second row is `i64::MIN`, whose magnitude has no positive twin in
// an `i64`, and the last line reads the answer back as text: a `to_string` that
// answered a view of a temporary buffer, or a buffer of the wrong length, prints a
// length or a byte that no longer matches the digits above.
// ---
fn main() {
    let n = 42i32;
    let neg = -7i64;
    let big = u64::MAX;
    let small = 255u8;
    let least = i64::MIN;
    println!("{} {} {} {}", n.to_string(), neg.to_string(), big.to_string(), small.to_string());
    println!("{}", least.to_string());
    println!("{} {} {}", true.to_string(), 'x'.to_string(), 1.5f64.to_string());
    let joined = 12.to_string();
    println!("{} {}", joined.len(), joined.as_bytes()[1]);
}
