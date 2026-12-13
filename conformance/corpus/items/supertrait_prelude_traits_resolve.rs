// kind = "pass"
// stdout = "declared\n"
// exit = 0
//
// A trait declaration whose supertraits are prelude names the crate never imports:
// `From`, `PartialOrd` and a `Copy`-promised `Sized` beside an operator applied to
// `Self`. rustc resolves those from its own prelude, and this build resolved only
// the ones an `impl` or an import had already materialised, so `zmij`'s
// `trait UInt` stopped at `E0405 cannot find trait From` before its body was read.
// A bound on a parameter got its row this way already; a supertrait now does too.
//
// What this does not prove: that `impl UInt for u32` can discharge those bounds —
// `u32: From<u8>` and `u32: PartialOrd` need impl rows this build has not written,
// and until they exist that impl refuses with E0277. The declaration is the shape
// this case pins, because it is the wall the crate reached first.
// ---
use core::ops::Add;

trait Total: Copy + From<u8> + PartialOrd + Add<Output = Self> {}

fn main() {
    println!("declared");
}
