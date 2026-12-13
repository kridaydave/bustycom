// kind = "pass"
// stdout = "42 6\n"
// exit = 0
//
// A supertrait applied to `Self` by value, discharged by the `Copy` bound beside
// it: `Copy` has `Sized` as its own supertrait, so a trait that names both `Copy`
// and an operator whose output is `Self` is rustc-valid, and the operator's
// implicit `Sized` is satisfied by `Copy`. The same declaration without `Copy` is
// rustc's E0277 (`Self` is `?Sized`), and this build still refuses that one.
// `zmij`'s `UInt` takes this shape, which is what its `src/traits.rs:25` needs
// before any of its bounds can be read at all.
// ---
use core::ops::Add;

trait Total: Copy + Add<Output = Self> {}

impl Total for u32 {}

fn twice<T: Total>(a: T, b: T) -> T {
    a + b
}

fn main() {
    println!("{} {}", twice(20u32, 22u32), twice(3u32, 3u32));
}
