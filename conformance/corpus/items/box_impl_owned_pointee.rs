// kind = "pass"
// stdout = "hi hi\n"
// exit = 0
//
// `impl<T: Name> Name for Box<T>` over an *owning* pointee: `Box<String>`, reached
// through a field of a struct. The box's glue frees the string, and the call's
// borrow (`&Box<String>`) must be the one the box still owns — the same double-free
// class `items/box_take_owned_return.rs` pins for a `*b` read, here through a method
// of the box's own impl. Its own file because it is the drop that is under test: the
// scalar rows beside it would print the same answer whether the pointee were freed
// twice or once.
// ---
trait Name {
    fn name(&self) -> String;
}

impl Name for String {
    fn name(&self) -> String {
        self.clone()
    }
}

impl<T: ?Sized + Name> Name for Box<T> {
    fn name(&self) -> String {
        (**self).name()
    }
}

struct Holder {
    b: Box<String>,
}

fn main() {
    let h = Holder { b: Box::new(String::from("hi")) };
    println!("{} {}", h.b.name(), (*h.b).name());
}
