// `iter_mut` inside a chain: the item a chain hands is a copy, so a write through
// one would not reach the sequence. The `for` loop over the same call writes in
// place and is compiled; this spelling is refused by name rather than answered
// wrongly. (rustc compiles this, which is why the row carries `BUSTY002`.)
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.iter_mut().for_each(|x| *x = 7);
    println!("{}", v[0]);
}
