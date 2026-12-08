// kind = "refuse"
// code = "BUSTY002"
// stdout = "none\n"
// exit = 0
//
// A `std::path` method this build does not have is refused by name rather than
// as a missing method: `canonicalize` resolves through the file system, which no
// part of this surface does yet.
// ---
use std::path::Path;

fn main() {
    let path = Path::new("build/probe.rs");
    match path.canonicalize() {
        Ok(value) => println!("{}", value.display()),
        Err(_) => println!("none"),
    }
}
