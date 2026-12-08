// kind = "pass"
// stdout = "hi kept\ndropped now\n"
// exit = 0
//
// A wildcard `let` binds nothing and moves nothing, so the place stays usable
// afterwards; a wildcard over a temporary drops the value where the statement
// ends. Both shapes in one program, because the two are different lowerings.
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
}
