// kind = "pass"
// stdout = "3\n4\n7\n"
// exit = 0
//
// `Self(..)` is the type the block is implementing for, the same answer a
// `Self { .. }` literal already reads: a tuple struct's own constructor is named
// through it. `anstyle` writes `Self(0)` twelve times in one `const fn`, and the
// plain name lookup reported `cannot find function `Self``.
// ---
struct Color(u8);

impl Color {
    fn make(n: u8) -> Self { Self(n) }
    fn again(&self) -> Self { Self::make(self.0 + 1) }
    fn index(self) -> u8 { self.0 }
}

struct W<T>(T);

impl W<u8> {
    fn make() -> Self { Self(7) }
    fn get(&self) -> u8 { self.0 }
}

fn main() {
    println!("{}", Color::make(3).index());
    println!("{}", Color::make(3).again().index());
    println!("{}", W::<u8>::make().get());
}
