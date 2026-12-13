// The prelude impl rows a bound on a primitive needs: `u32: From<u8>`,
// `u32: Into<u64>` (the same impl read backwards) and `u32: PartialOrd`. No crate
// writes them and the floor does not spell them, so a bound naming one used to
// fail for a conversion rustc has in its sleep. The rule is the lossless one:
// an integer converts when every value of the source fits in the destination.
fn wider<T: From<u8> + Into<u64> + PartialOrd>(x: T) -> bool {
    x > T::from(1u8)
}

fn main() {
    println!("{} {}", wider(4u32), u64::from(7u8));
}
