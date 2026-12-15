// kind = "pass"
// stdout = "1 3 4 25\n"
// exit = 0
//
// `std::num::NonZeroU8` through the path serde writes: an `impl` whose self type is
// `num::NonZeroU8`, where `num` is a re-export of the module. serde_core 1.0.230's
// `impl_deserialize_num!` expands to `impl<'de> Deserialize<'de> for num::NonZeroU8`,
// so the path had to resolve for the crate to get past its own impl header — the
// `std::num` mirror listed every sibling (`NonZeroU8`'s seven cousins) and not it.
//
// The two impls are the shape that matters: a trait impl for the alias path, and a
// method on the type read through it.
// ---
use std::num::NonZeroU8;

trait Bump {
    fn bump(&self, by: u8) -> u8;
}

impl Bump for std::num::NonZeroU8 {
    fn bump(&self, by: u8) -> u8 {
        self.get() + by
    }
}

fn main() {
    let one: NonZeroU8 = NonZeroU8::new(1).unwrap();
    let two: std::num::NonZeroU8 = std::num::NonZeroU8::new(2).unwrap();
    println!("{} {} {} {}", one.get(), two.bump(1), one.bump(3), std::mem::size_of::<NonZeroU8>() * 25);
}
