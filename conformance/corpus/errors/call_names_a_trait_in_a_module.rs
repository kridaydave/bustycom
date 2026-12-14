// kind = "error"
// code = "E0423"
//
// The same call through a module path: `shapes::Marker` is a trait, so the path
// in call position is rustc's E0423 naming the trait behind it.
// ---
mod shapes {
    pub trait Marker {
        fn value(&self) -> u8;
    }
}

fn main() {
    shapes::Marker();
}
