// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// ---
// The same two references over a *generic* `Deref`: `W<T>: Deref<Target = T>`,
// so `rr.len()` on an `rr: &&W<String>` runs `W::deref` and then asks the text's
// own length. The dereference call's receiver has to reach the value the impl is
// written for, not the reference the program wrote.
use std::ops::Deref;

struct W<T>(T);

impl<T> Deref for W<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

fn main() {
    let w = W(String::from("xy"));
    let r = &w;
    let rr = &r;
    println!("{}", rr.len());
}
