// The obligation `trait Num: Copy` puts on an impl, asked of a subject with no
// size: `[u8]` is never `Copy`, because a slice has no values. rustc's E0277
// names the type the header wrote — "the trait bound `[u8]: Copy` is not
// satisfied" — and this was accepted while `impl Num for str` was refused,
// because a bare `[T]` reads as the pair `&[T]` and the pair is `Copy`.
trait Num: Copy {}

impl Num for [u8] {}

fn main() {}
