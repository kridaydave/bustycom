// kind = "pass"
// stdout = "rex 1\nrex 1\ndone\n"
// exit = 0
//
// TLDR: a struct payload read through a reference is a borrow of the struct, so
// its `String` and its `Vec` fields are read where they live.
//
// Bound by value, the payload's words are copied out of the option and the copy
// owns the same two buffers. On this build that surfaced twice: reading the
// `String` field moved it out of the copy, so the second read was `E0382`
// (`use of moved value: r.name`) and the program did not compile at all, while
// with the field read once the free at the end of the arm and the free at the end
// of `main` were the same buffer. Both are the one defect — a binding that owns
// what a borrow holds — so the case reads a `String` field and a `Vec` field
// twice each and demands rustc's exit code.
// ---
struct Rec {
    name: String,
    items: Vec<String>,
}

fn main() {
    let o: Option<Rec> = Some(Rec { name: String::from("rex"), items: vec![String::from("x")] });
    match &o {
        Some(r) => {
            println!("{} {}", r.name, r.items.len());
            println!("{} {}", r.name, r.items.len());
        }
        None => println!("none"),
    }
    println!("done");
}
