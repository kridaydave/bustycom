// kind = "refuse"
// code = "BUSTY002"
// phrase = "on a temporary (the view would outlive it)"
// stdout = "body\n"
// exit = 0
//
// A `&str` view of a **temporary**: `Holder { .. }.name()` is a view of the
// `String` field inside a value that is gone at the end of the statement. rustc
// accepts this program because the view is formatted before the temporary dies (its
// E0716 is the same call *bound* to a name and read on the next line, which
// `compiler/corpus/refusals/str_view_of_temporary.rs` pins), and this build has no
// temporary-lifetime rule to make that distinction, so it refuses the shape by name
// — exactly the rule `String::as_str`, `String::as_bytes` and
// `CString::as_bytes` already state, now held to the `&str` a declared method
// returns. A refusal is the honest answer here: the alternative is a view of a slot
// nothing keeps alive. A receiver that is a binding, or a `&str` that only passes
// through a method, stays accepted (`items/str_return_views`).
// ---
struct Holder {
    text: String,
}

impl Holder {
    fn name(&self) -> &str {
        self.text.as_str()
    }
}

fn main() {
    println!("{}", Holder { text: String::from("body") }.name());
}
