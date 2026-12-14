// kind = "pass"
// stdout = "len=2\n7 2\n7\n5\n"
// exit = 0
//
// `it.next()` over a vector whose element is a struct that owns a buffer: the
// element is taken *out*, so the answer is the whole value — the field that owns a
// buffer included. The scalar-only struct beside it is the bound: an element that
// fits in a register was already right, so the fault is a value whose fields are
// a pointer and a length, not the arm itself. The last line borrows the same
// elements through `v.iter()`, which hands the address the element sits at and
// must keep doing so.
// ---
struct W {
    s: String,
}

struct P {
    a: i64,
    s: String,
}

struct Only {
    a: i64,
}

fn main() {
    let v: Vec<W> = vec![W { s: String::from("ab") }];
    let mut it = v.into_iter();
    let w = it.next().unwrap();
    println!("len={}", w.s.len());

    let p: Vec<P> = vec![P { a: 7, s: String::from("ab") }];
    let mut pit = p.into_iter();
    let q = pit.next().unwrap();
    println!("{} {}", q.a, q.s.len());

    let o: Vec<Only> = vec![Only { a: 7 }];
    let mut oit = o.into_iter();
    println!("{}", oit.next().unwrap().a);

    let borrowed: Vec<W> = vec![W { s: String::from("ab") }, W { s: String::from("cde") }];
    let mut n = 0;
    for x in borrowed.iter() {
        n += x.s.len();
    }
    println!("{}", n);
}
