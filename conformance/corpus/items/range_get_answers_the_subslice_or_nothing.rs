// kind = "pass"
// stdout = "Some([20, 30])\nSome([20, 30, 40])\nSome([10, 20])\nNone\nSome(2)\n"
// exit = 0
//
// `s.get(a..b)` answers `Option<&[T]>`: the subslice when the range is inside the
// sequence and an empty option when it is not. `memchr`'s portable `memmem` asks for it
// and could not compile while the checked range form was refused by name.
//
// The shape is the one `strip_prefix` already composes — a guard, a `SliceRange` and
// `None` past it — with the range's own bounds as the guard. The `None` row is the one
// that matters: `3..9` is past the end, and an answer that clamps instead of refusing
// would print `Some([40])` here.
// ---
fn main() {
    let s = [10u8, 20, 30, 40];
    println!("{:?}", s.get(1..3));
    println!("{:?}", s.get(1..));
    println!("{:?}", s.get(..2));
    println!("{:?}", s.get(3..9));
    println!("{:?}", s.get(1..3).map(|x| x.len()));
}
