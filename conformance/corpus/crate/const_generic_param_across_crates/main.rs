// kind = "pass"
// stdout = "4 4\n"
// exit = 0
//
// `struct Arr<const N: usize>` is a declaration whose parameter stands for a
// *value*: `helper::Arr<4>` supplies `4` in the position the declaration marked
// `const`, and the type is four bytes.
//
// The record carried the parameter list as an arity of type parameters, so this
// crate's `4` at that position was "a constant where a type was expected" — the
// whole shape was refused. The marker crosses per position, and `[u8; N]` crosses
// as the const-sized array it is rather than as the layout one instantiation
// happened to have.
// ---
fn main() {
    let a: helper::Arr<4> = helper::Arr { data: [1, 2, 3, 4] };
    println!("{} {}", std::mem::size_of::<helper::Arr<4>>(), a.data[3]);
}
