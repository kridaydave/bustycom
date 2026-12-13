// kind = "refuse"
// code = "BUSTY002"
// phrase = "on a temporary (the view would outlive it)"
// stdout = "[119, 111, 114]\n"
// exit = 0
//
// A view of a **temporary**: `Blob { .. }.as_bytes()` points into a value that is gone
// at the end of the statement. rustc accepts this program because the view is consumed
// before the temporary dies (its E0716 is the same call *bound* to a name and read
// later), and this build has no temporary-lifetime rule to make that distinction, so it
// refuses the shape by name — exactly the rule `String::as_bytes` and `CString::as_bytes`
// already state, now held to the declared methods a slice return makes possible. A
// refusal is the honest answer here: the alternative is a view of a slot whose contents
// nothing keeps alive, which for `{ptr, i64}` is the easiest dangling pointer to build.
// ---
struct Blob {
    head: [u8; 3],
}

impl Blob {
    fn as_bytes(&self) -> &[u8] {
        &self.head
    }
}

fn main() {
    println!("{:?}", Blob { head: [119, 111, 114] }.as_bytes());
}
