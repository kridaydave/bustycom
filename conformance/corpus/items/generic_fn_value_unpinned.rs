// kind = "error"
// code = "E0283"
// ---
// A generic function read as a value where nothing names the instantiation. rustc
// defers the decision to a later use — `let f = twice; f(3u8)` compiles there,
// because the call settles `T` — and says `type annotations needed` when no use
// comes. This build settles every use at the expression that reads it, so the
// sentence is the same `type annotations needed` at the same binding rather than
// one instantiation's address taken for every `T`.
fn twice<T: Copy>(x: T) -> T {
    x
}

fn main() {
    let f = twice;
    println!("{}", std::mem::size_of_val(&f));
}
