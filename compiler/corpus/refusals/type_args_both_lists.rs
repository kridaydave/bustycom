// Two type-argument lists in one call — one on the type and one on the function —
// are two spellings of one call, and this build reads one list. rustc reads both,
// so the fixture writes a call rustc builds: `MaybeUninit::<u8>::uninit::<u8>()`
// supplies a second list to a function that takes none, which rustc refuses as
// E0107 and which therefore says nothing about where this build's gap is.
struct Wrapper<T>(T);

impl<T> Wrapper<T> {
    fn pair<U>(self, u: U) -> (T, U) {
        (self.0, u)
    }
}

fn main() {
    let (a, b) = Wrapper::<i32>::pair::<u8>(Wrapper(1i32), 2u8);
    println!("{} {}", a, b);
}
