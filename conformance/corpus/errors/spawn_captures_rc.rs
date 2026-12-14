// kind = "error"
// code = "E0277"
//
// `thread::spawn`'s bound is `F: Send`, and an `Rc` is not: rustc refuses this with
// E0277 naming the `Rc`. This build has no `Send` trait to bound with, so the one
// call where it matters is checked directly — over the whole captured environment,
// not just the closure's outer type.
//
// The failure this guards is worse than a wrong refusal: before the check the
// program reached codegen with an unapplied `Rc<..>` and aborted with `BUSTY001`,
// an internal invariant on input rustc classifies. Every thread that shared the
// `Rc` would have raced as well.
// ---
use std::rc::Rc;
use std::thread;

fn main() {
    let shared = Rc::new(5);
    let handle = thread::spawn(move || Rc::strong_count(&shared));
    println!("{}", handle.join().unwrap());
}
