// kind = "pass"
// stdout = "2 6 4\n"
// exit = 0
//
// A vector in a struct field: the place projects to the field and then to the
// vector's words, which is the same walk a local takes.
// ---
struct Track {
    points: Vec<i64>,
    count: usize,
}

fn main() {
    let mut t = Track { points: Vec::new(), count: 0 };
    t.points.push(1);
    t.points.push(5);
    t.count = t.points.len();
    println!("{} {} {}", t.count, t.points[0] + t.points[1], t.points.capacity());
}
