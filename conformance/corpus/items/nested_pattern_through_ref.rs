// kind = "pass"
// stdout = "deep\n4 deep\ndone\n"
// exit = 0
//
// TLDR: a nested pattern over a borrowed option binds the payload by reference,
// so the arm ends owning nothing and the option is still there to read.
//
// A struct payload matched through a reference is an ordinary shape, and it used
// to copy the payload into a local typed by value. That local was marked the
// owner and released where the arm ended, so the option behind the borrow was
// left pointing at freed memory: the arm printed the right answer and the *next*
// read of the option was a double free (exit 134 on the build before this fix).
// The second match here is that next read, and it prints the length and the text
// so a freed buffer cannot pass as "formatted fine".
//
// ---
struct P {
    name: String,
}

fn main() {
    let o: Option<P> = Some(P { name: String::from("deep") });
    match &o {
        Some(P { name }) => println!("{name}"),
        None => println!("none"),
    }
    match &o {
        Some(p) => println!("{} {}", p.name.len(), p.name),
        None => println!("none"),
    }
    println!("done");
}
