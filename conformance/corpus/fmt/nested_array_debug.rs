// kind = "pass"
// stdout = "2\n[[1, 2], [3, 4]]\n[\n    [\n        1,\n        2,\n    ],\n    [\n        3,\n        4,\n    ],\n]\n[]\n[[\"a\"], [\"b\"]]\n"
// exit = 0
//
// `[T; N]` whose element is itself `[T; N]`. The fixed array is an element row
// now (`ElemTy::Array`), the way a vector and a nested option already were, and
// its width is the row's own — before that the shape was refused where the type
// was written ("an array whose element is `[i64; 2]`, which is not a shape this
// build holds in a sequence"), so `[[i32; 2]; 2]` was not a value at all. The
// alternate form indents the inner list one level further, which is what a
// nest of two containers looks like under `rustc`.
// ---
fn main() {
    let m: [[i64; 2]; 2] = [[1, 2], [3, 4]];
    println!("{}", m[0][1]);
    println!("{:?}", m);
    println!("{:#?}", m);
    let empty: [[i64; 2]; 0] = [];
    println!("{:?}", empty);
    let names: [[&str; 1]; 2] = [["a"], ["b"]];
    println!("{:?}", names);
}
