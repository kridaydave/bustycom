// A shift takes its width from the integer it is compared with or used as: itoa's
// `n < 1 << 83` on a `u128` shifts a `u128` rather than the fallback, which is the
// guard its `udivmod_1e19` opens with. The count of a shift is any integer type,
// and a literal further out takes the other side's type.

fn small(n: u128) -> bool {
    n < 1 << 83
}

fn wide(n: u128) -> u128 {
    n >> 62
}

fn main() {
    println!("{}", small(5u128));
    println!("{}", small(1u128 << 100));
    println!("{}", wide((3u128) << 70));

    let bounded: u64 = 5;
    if bounded < 1u64 << 40 {
        println!("under");
    }
    let hundred: u128 = 1 << 100;
    println!("{}", hundred / (1 << 98));

    let eight: u8 = 1;
    println!("{}", eight << 7);
}
