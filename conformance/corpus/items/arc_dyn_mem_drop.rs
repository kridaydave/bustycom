// kind = "pass"
// stdout = "6\nrelease 6\nafter\n"
// exit = 0
//
// `std::mem::drop` on a handle of a trait object. `drop<T>(t: T)` is declared
// `T: ?Sized`, and the object is not sized, so the call has to take the handle as
// the `Arc<dyn Speak>` it is rather than unsizing it again to the bare object.
//
// The order is the whole claim: the release runs at the call, so the destructor's
// line comes before `after`. A build that dropped at the end of the scope instead
// prints `after` first, which is a program that no longer means what rustc's does.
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
    let object: std::sync::Arc<dyn Speak> = std::sync::Arc::new(Echo { value: 6 });
    println!("{}", object.say());
    std::mem::drop(object);
    println!("after");
}
