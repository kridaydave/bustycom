// kind = "pass"
// stdout = "5 x\n"
// exit = 0
//
// A variant pattern written through the module that re-exported it
// (`hidden::Ok`, where `hidden` is `pub use core::result::Result::{Ok, Err}`)
// resolves as that enum's variant rather than a type path. And `_ = s;` reads a
// place without moving or dropping it, as rustc's wildcard assignment does.
// ---
mod hidden {
    pub use core::result::Result::{Ok, Err};
}

fn f(x: u8) -> Result<u8, ()> {
    match hidden::Ok(x) {
        hidden::Ok(v) => Ok(v),
        hidden::Err(e) => Err(e),
    }
}

fn main() {
    let s = String::from("x");
    _ = s;
    println!("{} {}", f(5).unwrap(), s);
}
