// kind = "error"
// code = "E0005"
//
// `for Some(x) in v.iter()`: a payload pattern in the head covers the `Some` tag
// only, so the loop binding is refutable and rustc refuses it as `E0005`
// ("pattern `&None` not covered").
//
// This build refused the same program already, but under `E0004`: the head
// reaches the binder `match` uses, and that binder's exhaustiveness question was
// the only one asked there. rustc asks the same covers walk and names the answer
// for the construct it is about, so the code is the `for` binding's.
// ---
fn main() {
    let v = vec![Some(1i64), None];
    for Some(x) in v.iter() {
        println!("{x:?}");
    }
}
