// kind = "pass"
// stdout = "busty|busty\n5\nview true\n"
// exit = 0
//
// A declared method that returns `&str`: `fn name(&self) -> &str` viewing its own
// `String` field, called on a binding and through a `&Holder` parameter, returned
// from a function that only holds the borrow, and a `String` local's `as_str` held
// across statements. Every one of these is a view of storage the caller owns, which
// is the half of the temporary-receiver rule that must stay accepted: the rule
// refuses a temporary receiver (`errors/str_view_of_temporary_receiver`), and a
// widening that took this file with it would have refused the shape a `&str` return
// exists for.
// ---
struct Holder {
    text: String,
}

impl Holder {
    fn name(&self) -> &str {
        self.text.as_str()
    }
}

fn name_of(h: &Holder) -> &str {
    h.name()
}

fn label(x: &str) -> &str {
    x
}

fn main() {
    let h = Holder { text: String::from("busty") };
    println!("{}|{}", h.name(), name_of(&h));
    println!("{}", h.name().len());
    let owned = String::from("view");
    let held = owned.as_str();
    println!("{} {}", held, label(held) == "view");
}
