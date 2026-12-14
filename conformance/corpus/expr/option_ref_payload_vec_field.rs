// kind = "pass"
// stdout = "2\n2\ndone\n"
// exit = 0
//
// TLDR: a `Vec` inside a `Some` payload behind a reference is a buffer that is
// read through the borrow and freed once — the shape that printed every line of
// its output and then died in the allocator.
//
// The payload here is a struct whose only field is a `Vec<String>`, which is the
// `Option<Vec<String>>` defect in the shape that showed it worst: bound by value,
// the arm's copy released the vector's element buffer at the end of the arm and
// `o` released it again going out of `main`. The output was complete and correct
// first, so only the exit code can see it — `SIGSEGV` (139) on the build before
// the fix, 0 now.
// ---
struct Holder {
    items: Vec<String>,
}

fn main() {
    let o: Option<Holder> = Some(Holder { items: vec![String::from("x"), String::from("y")] });
    match &o {
        Some(h) => {
            println!("{}", h.items.len());
            println!("{}", h.items.len());
        }
        None => println!("none"),
    }
    println!("done");
}
