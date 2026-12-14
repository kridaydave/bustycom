// kind = "pass"
// stdout = "Some([1, 2, 3])\nSome([\"q\"])\nNone\nSome([7, 8])\ndone\n"
// exit = 0
//
// TLDR: `{:?}` of an `Option` whose payload is a sequence prints the list, through
// the same loop a sequence's own Debug uses.
//
// The payload printer knew scalars, a `String`, a struct, a tuple and `&[u8]`, and
// nothing else that iterates — so `{:?}` of `Some(vec![1, 2, 3])` was `BUSTY001`,
// "the body cannot be lowered past this expression". That is a hole and not a
// boundary: the list printer already existed for the payload's own type, and the
// only thing missing was the arm that hands a vector, a slice or an array payload
// to it. Three element widths and a `Vec<String>` are here so the arm is not held
// up by one shape, and the `None` case is the tag alone.
// ---
fn main() {
    let bytes: Option<Vec<u8>> = Some(vec![1, 2, 3]);
    println!("{:?}", bytes);
    let words: Option<Vec<String>> = Some(vec![String::from("q")]);
    println!("{:?}", words);
    let view: Option<&[u8]> = None;
    println!("{:?}", view);
    let wide: Option<Vec<u8>> = Some(vec![7, 8]);
    println!("{:?}", wide);
    println!("done");
}
