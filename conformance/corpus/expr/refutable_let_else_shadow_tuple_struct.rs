// kind = "error"
// code = "E0530"
//
// A tuple struct keeps its name in the value namespace, so a `let … else` head may not
// take it: rustc's `let bindings cannot shadow tuple structs`. The pattern path would
// have caught this spelling with its `match` sentence; the statement's `else` is what
// makes it a `let`, and the sentence has to say so.
// ---
struct P(u8);

fn main() {
    let p = P(7);
    let P = p else { return; };
    println!("done");
}
