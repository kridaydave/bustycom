// `iter_mut` hands out an item a write reaches the sequence through. This build's
// item is a copy, so the write would be lost; refused by name rather than answered
// wrongly. (rustc compiles this, which is why the row carries `BUSTY002`.)
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    for x in v.iter_mut() {
        println!("{}", x);
    }
}
