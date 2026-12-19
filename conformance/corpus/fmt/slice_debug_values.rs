// kind = "pass"
// stdout = "[1, 2, 3]\n[\n    1,\n    2,\n    3,\n]\n[]\n"
// exit = 0
//
// The same list for a slice: `&[u8]` printed and every other slice refused
// ("this build formats `&[u8]`, not every slice"), though the loop that writes
// it is the vector's and knows nothing about the element's width. An empty
// slice is `[]` in both forms.
// ---
fn main() {
    let v: Vec<i64> = vec![1, 2, 3];
    let s: &[i64] = &v;
    println!("{:?}", s);
    println!("{:#?}", s);
    let empty: &[i64] = &[];
    println!("{:#?}", empty);
}
