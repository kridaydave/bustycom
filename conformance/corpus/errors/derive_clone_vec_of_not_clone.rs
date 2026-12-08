// kind = "error"
// code = "E0277"
//
// A derived `Clone` over a vector clones every element, so the element has to be
// `Clone`: rustc's own E0277 for the bound the expansion needs, not a copy of the
// vector's words under a derive that claims to have cloned it.
// ---
struct Plain {
    value: u64,
}

#[derive(Clone)]
struct Held {
    values: Vec<Plain>,
}

fn main() {
    let a = Held { values: Vec::new() };
    let _b = a.clone();
}
