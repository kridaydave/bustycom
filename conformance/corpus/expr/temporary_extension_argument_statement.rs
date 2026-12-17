// kind = "pass"
// stdout = "drop ab\nafter 2\n"
// exit = 0
//
// The rule stops at the initialiser's own outermost borrow. A temporary borrowed
// into a **call argument** is not extended: `take(&Noisy(..))` builds the slot for
// the length of the call, the argument's value is released where the statement
// ends, and rustc prints the drop line before `after`. A fix that extended every
// borrowed temporary would move that line below `after`, so this case pins the
// sentence the extension is not allowed to move.
// ---
struct Noisy(String);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn take(n: &Noisy) -> usize {
    n.0.len()
}

fn main() {
    let k = take(&Noisy(String::from("ab")));
    println!("after {}", k);
}
