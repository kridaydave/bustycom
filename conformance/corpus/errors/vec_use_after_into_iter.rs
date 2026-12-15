// kind = "error"
// code = "E0382"
//
// `into_iter()` takes the vector by value, so a use of the binding afterwards is
// rustc's "borrow of moved value". The call answers the walk rather than the
// container it emptied, and the move is the same one `for x in v` makes.
// ---
fn main() {
    let v: Vec<u8> = vec![1, 2];
    let mut it = v.into_iter();
    println!("{:?}", it.next());
    println!("{}", v.len());
}
