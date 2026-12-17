// kind = "error"
// code = "E0308"
//
// Distinct uses of `impl Trait` are distinct opaque types even when they are
// written the same way: `left()` and `right()` both answer `impl Display` over
// `i32`, and rustc still refuses `if pick { left() } else { right() }` with
// E0308, "expected opaque type, found a different opaque type". A build that
// compares the two by the type behind them reads this as one `i32` twice. The
// value each one answers is still usable on its own — `impl_trait_return.rs` is
// that half.
// ---
fn left() -> impl std::fmt::Display {
    1i32
}

fn right() -> impl std::fmt::Display {
    2i32
}

fn main() {
    let pick = true;
    let value = if pick { left() } else { right() };
    println!("{}", value);
}
