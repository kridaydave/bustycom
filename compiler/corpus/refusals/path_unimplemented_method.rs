use std::path::Path;

fn main() {
    let path = Path::new("build/probe.rs");
    match path.canonicalize() {
        Ok(value) => println!("{}", value.display()),
        Err(_) => println!("none"),
    }
}
