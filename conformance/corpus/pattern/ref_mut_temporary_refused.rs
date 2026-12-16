// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `ref mut` binding of a temporary"
// stdout = "hi!\n"
// exit = 0
// ---
// A `ref mut` binding of a scrutinee that is a *temporary*: `make()` has no
// place of its own, and rustc keeps the temporary alive to the end of the block
// for exactly this shape (temporary lifetime extension), which is why the
// program prints `hi!` there.
//
// This build lowers a statement's temporary and releases it where the statement
// ends, so a binding naming the temporary's field would read freed storage —
// the `String` here is the payload that makes that visible. Refusing by name is
// the difference between a program that would print `hi!` and one that would
// print an empty line out of memory it no longer owns; extending the temporary's
// life to the binding's scope is a lifetime rule this build has not written yet.
struct Text {
    text: String,
}

fn make() -> Text {
    Text { text: String::from("hi") }
}

fn main() {
    let Text { text: ref mut t } = make();
    t.push('!');
    println!("{}", t);
}
