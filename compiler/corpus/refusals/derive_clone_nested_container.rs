// A container inside a container: the type itself is fine (`Vec<Vec<i64>>` is a
// vector like any other), and the derive refuses the field by name because it
// writes one level of element-wise walk, not two.
#[derive(Clone)]
struct Grid {
    rows: Vec<Vec<i64>>,
}

fn main() {
    let a = Grid { rows: Vec::new() };
    let _b = a.clone();
}
