// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// ---
// A generic inherent method through two shared references: `rr.get()` on an
// `rr: &&W<String>`, where `W<T>::get(&self) -> &T`. The call was handed the
// address of the *reference*, so the callee read a stack word as the `String`
// header and printed `94760089584288` — a wrong value, which is the one class no
// diagnostic can catch.
struct W<T>(T);

impl<T> W<T> {
    fn get(&self) -> &T {
        &self.0
    }
}

fn main() {
    let w = W(String::from("xy"));
    let r = &w;
    let rr = &r;
    println!("{}", rr.get().len());
}
