// kind = "pass"
// stdout = "7 7\n"
// exit = 0
//
// A value whose type is an *instantiation* of a `Copy` generic struct is read, not
// moved: `#[derive(Clone, Copy)] struct Pair<V>` makes `Pair<u64>` copyable, so the
// second use of `a` is legal. The instantiation is interned before the literal's
// argument is known (`Pair<?0>`), and the copy question therefore has to be asked
// at the argument the body settled — asked at the open row it answers nothing, and
// the value moves.
// ---
#[derive(Clone, Copy)]
struct Pair<V> {
    v: V,
}

fn main() {
    let a = Pair { v: 7u64 };
    let b = a;
    println!("{} {}", a.v, b.v);
}
