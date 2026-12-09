// kind = "pass"
// stdout = "340282366920938463463374607431768211455 18446744073709551615 42\n"
// exit = 0
//
// A turbofish on a builtin method names what inference would otherwise have to
// find: `parse::<u128>()` reads a width wider than `u64`, and the plain `parse()`
// beside it is settled by the type of the place it lands in.
// ---
fn main() {
    let wide: u128 = "340282366920938463463374607431768211455".parse::<u128>().unwrap();
    let narrow = "18446744073709551615".parse::<u64>().unwrap();
    let inferred: u64 = "42".parse().unwrap();
    println!("{} {} {}", wide, narrow, inferred);
}
