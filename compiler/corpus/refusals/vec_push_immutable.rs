// `push` takes `&mut self`: a binding that is not `mut` cannot lend it, which is
// rustc's E0596.
fn main() {
    let v: Vec<i32> = Vec::new();
    v.push(1);
}
