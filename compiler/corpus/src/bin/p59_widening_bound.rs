// A bound written over a conversion is a fact about the type, not only about the
// call: `fn widen<T: Into<u64>>` may call `value.into()` because every `T` the
// bound admits has the conversion. The primitive half of that matrix is the
// lossless one — an integer converts into any wider type of its own signedness —
// which no crate writes as an impl and the floor does not spell either, so it has
// to be answered where the bound is discharged. The last two lines are the same
// conversion a *crate* declares, and the concrete `.into()`, so the three paths
// (builtin bound, declared bound, body) are pinned together.
fn widen<T: Into<u64>>(value: T) -> u64 {
    value.into()
}

struct Small(u64);

impl From<Small> for u64 {
    fn from(small: Small) -> u64 {
        small.0
    }
}

fn main() {
    println!("{}", widen(7u8));
    println!("{}", widen(300u16));
    println!("{}", widen(70_000u32));
    println!("{}", widen(u64::MAX));
    println!("{}", widen(Small(42)));
    let direct: u64 = 300u32.into();
    println!("{}", direct);
}
