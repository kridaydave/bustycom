// kind = "pass"
// stdout = "3\nrelease 3\n"
// exit = 0
//
// The unsizing coercion on a handle something already owns: `first` is an
// `Arc<Echo>` and the annotated binding takes the `Arc<dyn Speak>`. Nothing is
// allocated here — the same block moves, with the table as its second word — so
// the value must be freed once, at the object's own release, and not at the end of
// either binding.
//
// A build that released the block at the coercion, at the inner binding's scope or
// at both prints the destructor line at the wrong place (`release 3` before `3`)
// or twice, and one that released neither leaks. Verified under
// `valgrind --leak-check=full --error-exitcode=1`: exit 0.
// ---
trait Speak {
    fn say(&self) -> i64;
}

struct Echo {
    value: i64,
}

impl Speak for Echo {
    fn say(&self) -> i64 {
        self.value
    }
}

impl Drop for Echo {
    fn drop(&mut self) {
        println!("release {}", self.value);
    }
}

fn main() {
    let first = std::sync::Arc::new(Echo { value: 3 });
    let object: std::sync::Arc<dyn Speak> = first;
    println!("{}", object.say());
}
