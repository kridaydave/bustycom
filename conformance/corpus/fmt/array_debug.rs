// kind = "pass"
// stdout = "[1, 2, 3]\n[true, false]\n[1.5, 2.0]\n[\"x\", \"yy\"]\n[\"s\"]\n['q', '\\'']\n[]\n[7]\n"
// exit = 0
//
// `{:?}` on a fixed array. rustc's `impl<T: Debug, const N: usize> Debug for
// [T; N]` writes the element list `[T]`'s impl writes, so an array of numbers,
// `bool`s, floats, text, `String`s and `char`s prints exactly what a vector of
// the same elements prints — the `char` quoted and escaped, the text quoted.
// The array that held only bytes (`[u8; N]`) already printed; every other
// element type refused with "this build formats integers, `bool`, string
// slices and types that implement `Debug`", which is how BUST-227's array walk
// lost the value it meant to watch: the print refused, and the test read as
// inconclusive rather than broken. An empty array is `[]` in both forms.
// ---
fn main() {
    let ints = [1i64, 2, 3];
    println!("{:?}", ints);
    let bools = [true, false];
    println!("{:?}", bools);
    let floats = [1.5f64, 2.0];
    println!("{:?}", floats);
    let texts = ["x", "yy"];
    println!("{:?}", texts);
    let owned = [String::from("s")];
    println!("{:?}", owned);
    let chars = ['q', '\''];
    println!("{:?}", chars);
    let empty: [i64; 0] = [];
    println!("{:?}", empty);
    let one = [7u8];
    println!("{:?}", one);
}
