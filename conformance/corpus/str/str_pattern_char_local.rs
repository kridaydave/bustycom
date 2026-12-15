// kind = "pass"
// stdout = "true false false\ntrue false true\nSome(1) None\nfalse false\n"
// exit = 0
//
// A `char` **variable** where `str::starts_with` and its family take a `P: Pattern`.
// A `char` literal is folded to text at the call; a variable has no bytes until the
// test runs, and this build handed the scalar itself to kernels that read a
// `{ptr, i64}`, so codegen refused the program with a `BUSTY001` naming a `char`
// indexed or sliced. The pattern is now encoded into a four-byte slot at the test,
// so the width below 0x80 and above it both compare however many bytes the scalar
// spells. The empty text is the other edge: a pattern of no bytes matches nothing,
// and rustc's answer is `false` for both ends.
// ---
fn main() {
    let text = "héllo";
    let a = 'h';
    let e = 'é';
    let z = 'z';
    let end = 'o';
    println!("{} {} {}", text.starts_with(a), text.starts_with(e), text.starts_with(z));
    println!("{} {} {}", text.ends_with(end), text.ends_with(e), text.contains(e));
    println!("{:?} {:?}", text.find(e), text.find(z));
    let empty = "";
    println!("{} {}", empty.starts_with(a), empty.ends_with(a));
}
