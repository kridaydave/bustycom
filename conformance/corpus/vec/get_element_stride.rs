// kind = "pass"
// stdout = "10\n20\n30\nnone\nslice 30\n3 4\n9\n"
// exit = 0
//
// TLDR: a `get` that crosses a function boundary addresses the element it was
// asked for, at every struct width.
//
// `get` answers `Option<&T>`, and the `getelementptr` that names the element is
// an index over `T` — but a body whose only mention of `T` was through that
// `Option<&T>` never emitted `%adtT`, and a `getelementptr` on a type the
// module does not define indexes with a stride the encoder reads as zero. Every
// index addressed the first element. Nothing refused and nothing warned: the
// program printed another element's data.
//
// The same `get` written inline was correct, because that body also builds the
// elements and so names their type; the same function over `i32` was correct,
// because a scalar needs no `%adt`. Both are here beside the struct cases, and
// each index is asked for explicitly so an index lost to zero cannot hide behind
// an answer that happens to be right — the `Pair` element is two words wide and
// the `Small` one is not, so one stride cannot satisfy both by luck.
// ---
struct Small {
    x: i32,
    y: bool,
}

struct Pair {
    a: i32,
    b: i32,
}

fn pick(v: &Vec<Small>, at: usize) -> Option<&Small> {
    v.get(at)
}

fn pick_slice(v: &[Small], at: usize) -> Option<&Small> {
    v.get(at)
}

fn pick_pair(v: &Vec<Pair>, at: usize) -> Option<&Pair> {
    v.get(at)
}

fn pick_num(v: &Vec<i32>, at: usize) -> Option<&i32> {
    v.get(at)
}

fn main() {
    let v = vec![Small { x: 10, y: true }, Small { x: 20, y: false }, Small { x: 30, y: true }];
    match pick(&v, 0) {
        Some(s) => println!("{}", s.x),
        None => println!("none"),
    }
    match pick(&v, 1) {
        Some(s) => println!("{}", s.x),
        None => println!("none"),
    }
    match pick(&v, 2) {
        Some(s) => println!("{}", s.x),
        None => println!("none"),
    }
    match pick(&v, 3) {
        Some(s) => println!("{}", s.x),
        None => println!("none"),
    }
    match pick_slice(&v, 2) {
        Some(s) => println!("slice {}", s.x),
        None => println!("none"),
    }
    let p = vec![Pair { a: 1, b: 2 }, Pair { a: 3, b: 4 }];
    match pick_pair(&p, 1) {
        Some(q) => println!("{} {}", q.a, q.b),
        None => println!("none"),
    }
    let n = vec![7, 8, 9];
    match pick_num(&n, 2) {
        Some(k) => println!("{}", k),
        None => println!("none"),
    }
}
