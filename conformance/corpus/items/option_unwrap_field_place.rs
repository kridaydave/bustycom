// kind = "pass"
// stdout = "4 7\n2\n"
// exit = 0
//
// A consuming `Option` method whose receiver is a *field* place. `s.text.unwrap()`
// moves the payload out of the slot, so the slot has to be cut — zeroed — or the
// glue that walks the struct at the end of the scope frees the same buffer the
// answer now owns. That is what this program did before the fix: it printed the
// right answer and then aborted with `free(): double free detected in tcache 2`.
//
// The second line is the partial move rustc allows and this build must keep: the
// sibling field `count` is untouched and still readable. `unwrap_or` is the same
// take with a fallback, and it was the second spelling of the same defect.
// ---
struct Inner {
    text: Option<String>,
    count: u32,
}

fn main() {
    let a = Inner { text: Some(String::from("abcd")), count: 7 };
    let whole = a.text.unwrap();
    println!("{} {}", whole.len(), a.count);
    let b = Inner { text: Some(String::from("xy")), count: 1 };
    let fallback = b.text.unwrap_or(String::from("zzzz"));
    println!("{}", fallback.len());
}
