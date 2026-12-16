// kind = "pass"
// stdout = "2 6 9\n"
// exit = 0
//
// A function **item** cast to a function **pointer** of its own shape is one address
// spelled twice, and rustc takes it. `memchr` writes `find_fallback as RealFn` in its
// `unsafe_ifunc!` arm, where `RealFn` is an `unsafe fn` pointer type and the item is
// the `unsafe fn` declared beside it, so the crate could not compile while this was
// `E0605 non-primitive cast`.
//
// The rule is rustc's: the parameters and the return type must agree, and unsafety
// may differ in the safe-to-unsafe direction only. A pointer of a different shape
// stays `E0605`, which is what keeps this from admitting any pointer at all, and the
// result is called through its own type below rather than merely produced.
// ---
unsafe fn plus(x: u8) -> u8 {
    x.wrapping_add(1)
}

fn safe(x: u8) -> u8 {
    x.wrapping_mul(3)
}

fn main() {
    let a = plus as unsafe fn(u8) -> u8;
    let b = safe as fn(u8) -> u8;
    let c = safe as unsafe fn(u8) -> u8;
    println!("{} {} {}", unsafe { a(1) }, b(2), unsafe { c(3) });
}
