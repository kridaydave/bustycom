// kind = "pass"
// stdout = "hello\nhello\ndone\n"
// exit = 0
//
// TLDR: a `Some` payload read through a reference is bound by reference, so the
// option behind the borrow still owns the `String` and frees it once.
//
// `match &o` reads through the reference, which is rustc's default binding mode,
// and `s` is a `&String` there. Bound by value instead, the binding copies the
// string's three words out of the option, marks itself the owner and frees the
// buffer where the arm ends — and `o` frees the same buffer again when it goes.
// The value printed is right either way, which is why this case reads it twice
// and demands the exit code: the defect is a `free(): double free detected`
// after the last line of output, exit 134 where rustc exits 0.
// ---
fn main() {
    let o: Option<String> = Some(String::from("hello"));
    match &o {
        Some(s) => {
            println!("{s}");
            println!("{s}");
        }
        None => println!("none"),
    }
    println!("done");
}
