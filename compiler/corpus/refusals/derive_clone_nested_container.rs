// A container inside a container is a walk this build does not write: a vector's
// element here is a number, a `bool`, a `char`, a struct or an enum, so the
// derive refuses the field by name rather than writing an impl that cannot compile.
#[derive(Clone)]
struct Grid {
    rows: Vec<Vec<i64>>,
}

fn main() {
    let a = Grid { rows: Vec::new() };
    let _b = a.clone();
}
