// kind = "pass"
// stdout = "513 2\n"
// exit = 0
//
// `#[cfg]` on an *associated item* of an `impl`: the arm for this host is the one
// collected, and the other arm names a type no target here has (`uint16x8_t`),
// which is zmij's `impl` in `lib.rs`. Keeping every cfg'd associated item made the
// aarch64 arm the binding and the crate refused `E0425 cannot find type`.
// ---
trait Digits {
    type Dec;
    const WIDTH: usize;
}

struct Shuffle;

impl Digits for Shuffle {
    #[cfg(target_arch = "aarch64")]
    type Dec = uint16x8_t;
    #[cfg(not(target_arch = "aarch64"))]
    type Dec = u16;

    #[cfg(target_arch = "aarch64")]
    const WIDTH: usize = 8;
    #[cfg(not(target_arch = "aarch64"))]
    const WIDTH: usize = 2;
}

fn main() {
    let digit: <Shuffle as Digits>::Dec = 513;
    println!("{} {}", digit, <Shuffle as Digits>::WIDTH);
}
