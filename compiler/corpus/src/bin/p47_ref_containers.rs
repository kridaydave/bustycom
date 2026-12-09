// A reference whose pointee is a container rather than a struct: `&Vec<T>`,
// `&mut Vec<T>`, `&String` and `&Option<T>` resolve to the referent the checker
// already knows. A method called through one is the pointee's method, a write
// through `&mut` is a write through the reference (and `&` refuses it), and a
// reference handed on to another function keeps its referent instead of coercing
// to a slice.

struct Bucket {
    items: Vec<i64>,
}

// `&mut Vec<i64>` written and called in a loop.
fn fill(out: &mut Vec<i64>, n: i64) {
    let mut i = 0;
    while i < n {
        out.push(i * 2);
        i = i + 1;
    }
}

// The same reference passed on: `out` is a `&mut Vec<i64>` at the call.
fn fill_twice(out: &mut Vec<i64>, n: i64) {
    fill(out, n);
    fill(out, n);
}

fn len_of(xs: &Vec<i64>) -> usize {
    xs.len()
}

fn len_of_string(s: &String) -> usize {
    s.len()
}

fn present(o: &Option<i64>) -> bool {
    o.is_some()
}

// A field reached through a `&mut` struct reference is a place the write lands in.
fn push_into(b: &mut Bucket, v: i64) {
    b.items.push(v);
}

fn main() {
    let mut xs: Vec<i64> = Vec::new();
    fill(&mut xs, 3);
    println!("{}", xs.len());
    let mut ys: Vec<i64> = Vec::new();
    fill_twice(&mut ys, 2);
    println!("{}", ys.len());
    println!("{}", len_of(&xs));
    let s = String::from("hi");
    println!("{}", len_of_string(&s));
    let some: Option<i64> = Some(9);
    let none: Option<i64> = None;
    println!("{}", present(&some));
    println!("{}", present(&none));
    let mut b = Bucket { items: Vec::new() };
    push_into(&mut b, 4);
    println!("{}", b.items.len());
}
