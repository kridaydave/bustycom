// kind = "pass"
// stdout = "1 2 3\n3\n11 12 13\n4 6 7\n22 9\n23\n"
// exit = 0
// ---
// A field read through two references, off a parameter and off a local.
//
// `(**p).b` on a `p: &&S` used to answer `S`'s **first** field for every field
// named, and the shape needs two dereferences off a *parameter*, which no earlier
// row carried: the module's named-type walk knew a box's pointee and a captured
// address's, but not a written `&T`'s, so a body whose only sight of `S` was the
// parameter never wrote `%adtS` into the module. Every `getelementptr` index over a
// type the module does not declare has a stride of zero, which is why the answer
// was field zero rather than a crash or a refusal. The element arm had the same
// hole one step along — a tuple's members are written inline and the struct inside
// one was named nowhere else — so `(*t).0.b` on a `t: &(S, u8)` read field zero
// too.
//
// rustc's answer for the same file is byte-identical on both backends, and the
// three positions (first, middle, last field) are what tells a fix from a shift:
// a walk that dropped one dereference level would read the neighbours' values.
struct S {
    a: i32,
    b: i32,
    c: i32,
}

fn first(p: &&S) -> i32 {
    (**p).a
}
fn middle(p: &&S) -> i32 {
    (**p).b
}
fn last(p: &&S) -> i32 {
    (**p).c
}
fn deepest(p: &&&S) -> i32 {
    (***p).c
}
fn nested(p: &&Outer) -> u64 {
    (**p).inner.y
}

struct Inner {
    x: u64,
    y: u64,
}
struct Outer {
    head: u8,
    inner: Inner,
    tail: u16,
}

fn tuple_field(t: &(S, u8)) -> i32 {
    (*t).0.b
}

fn main() {
    let s = S { a: 1, b: 2, c: 3 };
    let r = &s;
    let rr = &r;
    let rrr = &rr;
    println!("{} {} {}", first(rr), middle(rr), last(rr));
    println!("{}", deepest(rrr));

    let local = S { a: 11, b: 12, c: 13 };
    let one = &local;
    let two: &&S = &one;
    println!("{} {} {}", (**two).a, (**two).b, (**two).c);

    let o = Outer { head: 4, inner: Inner { x: 5, y: 6 }, tail: 7 };
    let or = &o;
    let orr = &or;
    println!("{} {} {}", (**orr).head, nested(orr), (**orr).tail);

    let pair = (S { a: 21, b: 22, c: 23 }, 9u8);
    println!("{} {}", tuple_field(&pair), pair.1);
    println!("{}", pair.0.c);
}
