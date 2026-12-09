// kind = "pass"
// stdout = "true\nsmall\n4\n"
// exit = 0
//
// A shift written against a wider integer is that width: `n < 1 << 83` on a
// `u128` shifts a `u128`, and the count stays any integer. An unsuffixed literal
// further out takes the other side's type rather than the fallback.
// ---
fn big(n: u128) -> bool {
    n < 1 << 83
}

fn main() {
    println!("{}", big(5u128));

    let value: u64 = 5;
    if value < 1 << 40 {
        println!("small");
    } else {
        println!("big");
    }

    let hundred: u128 = 1 << 100;
    println!("{}", hundred / (1 << 98));
}
