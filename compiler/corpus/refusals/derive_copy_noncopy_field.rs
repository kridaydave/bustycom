// `#[derive(Copy)]` obliges every field to be `Copy`, and a `String` owns a
// buffer a second copy would free twice: rustc's E0204 on the same program.
#[derive(Clone, Copy)]
struct Label {
    text: String,
}

fn main() {
    let label = Label { text: String::from("x") };
    let copy = label;
    println!("{} {}", label.text, copy.text);
}
