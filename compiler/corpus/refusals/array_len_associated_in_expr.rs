// An associated constant is folded where the whole length is that path. Inside a
// larger expression it is a value this build does not have: rustc accepts
// `[u8; Self::N + 1]`, and this build refuses it by name rather than guessing the
// impl the length would read.
struct S;

impl S {
    const N: usize = 3;

    fn make() -> [u8; Self::N + 1] {
        [1; Self::N + 1]
    }
}

fn main() {
    println!("{}", S::make().len());
}
