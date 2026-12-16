// kind = "pass"
// stdout = "10\n6\n5 6\n12\n30\ndot 7\nline\n42\n6\n"
// exit = 0
//
// ---
// TLDR: a binding with no declared type over a *reference* is a reference —
// rustc's default binding mode — so `if let Some(v) = &opt { *v * 2 }` prints 10.
// Every pattern below matches a reference: an `Option` behind `&opt`, the same
// option behind a name bound to that reference, a struct behind `&p`, a tuple's
// elements behind `&t`, an enum payload behind `shapes.iter()`, and an option
// behind `&mut`. rustc binds each payload as `&payload` — copied payloads
// included — and the body dereferences it.
// This build bound a *copied* payload by value, which is the one case where the
// two rules disagreed: `v` was an `i32`, so the `*v` ordinary code writes was
// `E0614: type i32 cannot be dereferenced` on a program rustc accepts. The
// refusal is gone rather than narrowed: `pattern_binding_ty` takes the borrow
// whenever the payload has a reference shape here, copied or not, and only a
// payload it cannot borrow (`str`, a slice, a trait object) keeps the copy.
// The other direction is `errors/deref_of_a_value_binding.rs`: the same shape
// over an *owned* option binds the value, so the same `*v` is still `E0614`.
// `*v = 3` through the `&` binding is `E0594` and `let s: String = v` through it
// is the move it is in rustc; only `&mut` writes back, and the arm does.
struct Point {
    x: i32,
    y: i32,
}

enum Shape {
    Dot(i32),
    Line,
}

fn main() {
    let opt: Option<i32> = Some(5);
    if let Some(v) = &opt {
        println!("{}", *v * 2);
    }
    let r = &opt;
    if let Some(v) = r {
        println!("{}", *v + 1);
    }
    match &opt {
        Some(v) => println!("{} {}", *v, *v + 1),
        None => println!("none"),
    }
    let p = Point { x: 3, y: 4 };
    match &p {
        Point { x, y } => println!("{}", *x * *y),
    }
    let t = (10i32, 20i32);
    let (a, b) = &t;
    println!("{}", *a + *b);
    let shapes = vec![Shape::Dot(7), Shape::Line];
    for shape in shapes.iter() {
        match shape {
            Shape::Dot(n) => println!("dot {}", *n),
            Shape::Line => println!("line"),
        }
    }
    let mut counter = Some(1);
    if let Some(v) = &mut counter {
        *v += 41;
    }
    println!("{}", counter.unwrap());
    let nums = vec![1, 2, 3];
    let mut total = 0;
    for &n in &nums {
        total += n;
    }
    println!("{}", total);
}
