// kind = "pass"
// stdout = "hi kept\ndropped now\nafter\n"
// exit = 0
//
// A wildcard `let` over a place neither reads nor moves it, so the place stays
// usable afterwards; a wildcard over a value evaluates it and drops it where the
// statement ends — `after` below is what tells a statement-end drop from a
// block-end one. Both shapes in one program, because the two are different
// lowerings.
// ---
struct Noisy {
    name: &'static str,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("dropped {}", self.name);
    }
}

fn main() {
    let s = String::from("hi");
    let _ = s;
    println!("{s} kept");
    let _ = Noisy { name: "now" };
    println!("after");
}
