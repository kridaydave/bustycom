// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A boxed trait object's `as_ref()` is rustc's `impl<T: ?Sized> AsRef<T> for
// Box<T>`: `Box<dyn Any>::as_ref()` hands back the same two words — data beside
// table — as the borrowed object. `clap_builder`'s `value_parser.rs:266` writes
// exactly this call over `Box<dyn AnyValueParser>`, with no expected type on the
// match arm for the target to come from.
// ---
trait Any {
    fn v(&self) -> i64;
}

struct B(i64);

impl Any for B {
    fn v(&self) -> i64 {
        self.0
    }
}

fn main() {
    let o: Box<dyn Any> = Box::new(B(7));
    let r: &dyn Any = o.as_ref();
    println!("{}", r.v());
}
