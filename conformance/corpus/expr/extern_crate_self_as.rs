// kind = "pass"
// stdout = "7\n"
// exit = 0
// ---
// `extern crate self as name;` is the crate naming itself: rustc binds `name` to the
// crate root, and a crate that writes it — `syn` does — names its own items through
// it. Nothing else about the item changes.
extern crate self as this_crate;

pub struct Marker(u32);

impl Marker {
    pub fn value(&self) -> u32 {
        self.0
    }
}

fn main() {
    let m = this_crate::Marker(7);
    println!("{}", m.value());
}
