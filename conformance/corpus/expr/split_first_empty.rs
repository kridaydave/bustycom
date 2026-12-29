// kind = "pass"
// stdout = "None\n"
// exit = 0
//
// `split_first` on an empty slice returns `None`; the element index must not
// run before the length test.
// ---
fn main() {
    let v: &[i32] = &[];
    println!("{:?}", v.split_first());
}
