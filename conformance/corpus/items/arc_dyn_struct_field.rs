// kind = "pass"
// stdout = "8 16\nrelease 8\n"
// exit = 0
//
// A counted handle of a trait object held in a struct's field. The width is the
// pair — an address beside the table — so the struct measures 16, the same bytes
// rustc gives it, and the release is the *field's*: the handle is given up at the
// end of the value's scope, after the printed line.
//
// A build that measured the field one word would print 8, and one whose field
// release skipped the pair would leak the block (valgrind's 24 bytes) while still
// printing the right width.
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

struct Holder {
    inner: std::sync::Arc<dyn Speak>,
}

fn main() {
    let h = Holder { inner: std::sync::Arc::new(Echo { value: 8 }) };
    println!("{} {}", h.inner.say(), core::mem::size_of::<Holder>());
}
