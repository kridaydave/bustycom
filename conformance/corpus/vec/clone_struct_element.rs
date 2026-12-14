// kind = "pass"
// stdout = "2 4 6\n"
// exit = 0
//
// `v.clone()` over a struct element that owns no storage: the elements' bytes
// are the whole value, so the clone copies the block and each copied struct is
// an independent value. This is what makes `impl<T: Clone> Clone for Vec<T>`
// reach a `Vec` of a plain derived-`Clone` payload.
// ---
#[derive(Clone)]
struct P {
    x: i64,
    y: i64,
}

fn main() {
    let a = vec![P { x: 1, y: 2 }, P { x: 3, y: 4 }];
    let b = a.clone();
    let mut sx = 0;
    let mut sy = 0;
    for p in &b {
        sx += p.x;
        sy += p.y;
    }
    println!("{} {} {}", b.len(), sx, sy);
}
