// kind = "pass"
// stdout = "4\n5\n"
// exit = 0
//
// `Trait::method(receiver, …)` — rustc's UFCS spelling — takes its receiver as an
// ordinary argument, so a borrow written there is a borrow in an argument
// position: `Display::fmt(&s.escape_debug(), f)` is the body of anyhow's
// `impl Write for Quoted` (`src/context.rs`), and its receiver is a value the
// call itself made. The temporary's slot lives for the call, exactly as the
// autoref a method call builds does.
//
// The path had no argument position to widen in before this unit: a call through
// a trait resolved `Self` from its first argument and checked that argument with
// no expectation and no widening, so every `Trait::method(&make(..))` was the
// temporary-lifetime refusal.
// ---
trait Say {
    fn say(&self) -> i64;
}

struct W {
    n: i64,
}

impl W {
    fn new(n: i64) -> W {
        W { n }
    }
}

impl Say for W {
    fn say(&self) -> i64 {
        self.n
    }
}

fn main() {
    println!("{}", Say::say(&W::new(4)));
    println!("{}", Say::say(&W::new(5)));
}
