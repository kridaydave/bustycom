// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// `zmij` 1.0.23 writes its `UInt` trait's supertrait list through the imported
// module alias (`use core::ops::{…};` and, in `serde_json`'s
// `src/lexical/num.rs:127`, `ops::Add` binding `Output` to `Self`), and
// `ops::Shl<u8>` with `Output` bound to `Self` is the applied form, carrying both a
// positional argument and a binding. A
// bound's trait name is resolved where the bound is written, so the alias must
// name the same row the bare imported name does; `twice` is the generic body the
// bound then admits, and its value is what proves the bound is an obligation
// rather than a name.
// ---
use std::ops;

trait Word:
    Copy
    + ops::Add<Output = Self>
    + ops::Sub<Output = Self>
    + ops::Mul<Output = Self>
    + ops::Div<Output = Self>
    + ops::BitAnd<Output = Self>
    + ops::BitOr<Output = Self>
    + ops::Shl<u8, Output = Self>
    + ops::Shr<u32, Output = Self>
    + ops::BitOrAssign
    + ops::BitXorAssign
{
    type Signed: Ord;
}

impl Word for u32 {
    type Signed = i32;
}

fn twice<T: ops::Add<Output = T> + Copy>(x: T) -> T {
    x + x
}

fn main() {
    println!("{}", twice(21u32));
}
