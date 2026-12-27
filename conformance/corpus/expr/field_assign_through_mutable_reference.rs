// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// An assignment to a field of a call's answer that is a `&mut` reference:
// `path.segments.last_mut().unwrap().arguments = parenthesized` in syn. The
// reference is bound to the statement and the field is written through it.
// ---
struct Inner {
    a: u8,
}

struct Outer {
    v: Vec<Inner>,
}

fn f(o: &mut Outer) {
    o.v.last_mut().unwrap().a = 2;
}

fn main() {
    let mut o = Outer { v: vec![Inner { a: 0 }] };
    f(&mut o);
    println!("{}", o.v[0].a);
}
