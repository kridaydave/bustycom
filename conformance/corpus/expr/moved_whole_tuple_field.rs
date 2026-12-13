// kind = "pass"
// stdout = "4 7 3\nhey 2\n2 3\n5\n"
// exit = 0
//
// A *whole* tuple field moved out of its struct: `(Vec<u8>, i64)`, `(String, i64)`,
// `(Vec<u8>, Vec<u8>)` and a one-element `(Vec<u8>,)`. The tuple owns what its
// elements own, so the read is a partial move and the field is cut from the place
// it came from; master copied the tuple, which left the parent's glue to free the
// same buffers — `free(): double free detected`, and `Invalid free()` under
// valgrind. This is the shape `moved_tuple_field` does not cover, because that one
// moves an element out of the tuple rather than the tuple out of the struct.
// ---
struct A {
    p: (Vec<u8>, i64),
    tail: i64,
}

struct B {
    p: (String, i64),
}

struct C {
    p: (Vec<u8>, Vec<u8>),
}

struct D {
    p: (Vec<u8>,),
}

fn main() {
    let a = A { p: (vec![7u8; 4], 3), tail: 9 };
    let t = a.p;
    println!("{} {} {}", t.0.len(), t.0[0], t.1);
    let b = B { p: (String::from("hey"), 2) };
    let u = b.p;
    println!("{} {}", u.0, u.1);
    let c = C { p: (vec![1u8; 2], vec![2u8; 3]) };
    let w = c.p;
    println!("{} {}", w.0.len(), w.1.len());
    let d = D { p: (vec![3u8; 5],) };
    let x = d.p;
    println!("{}", x.0.len());
}
