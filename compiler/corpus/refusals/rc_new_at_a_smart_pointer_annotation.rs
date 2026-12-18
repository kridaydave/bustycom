// An annotation whose instantiation this build opens in a different frame from
// the one the call is settled in: `Rc<Box<Vec<u8>>>` at a `let`, with `Rc::new`
// answering it. rustc compiles the program and prints 3. Before BUST-807 the
// mismatch aborted the compiler (a panic out of `unify`, exit 101, no
// diagnostic); it is now refused by name, with rustc's own `E0308` sentence
// named in the words, because the annotation's instance and the call's cannot be
// joined here. Joining the two frames is its own unit and earns the real answer.
use std::rc::Rc;

fn main() {
    let b = Box::new(vec![1u8, 2, 3]);
    let h: Rc<Box<Vec<u8>>> = Rc::new(b);
    let _ = h;
    println!("ok");
}
