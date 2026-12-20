// kind = "pass"
// stdout = "15\n28\n32\n"
// exit = 0
//
// ---
// `&mut Box<T>` lends a `&mut T`, through the same `Deref` chain the shared
// spelling already walked: `Box`'s own `Deref`, at every depth, at every
// deref-coercion site. The chain's own mutability is the *wanted* reference's —
// a shared `&Box<T>` lends `&T` and nothing writable, which is the refusal
// `errors/shared_box_does_not_lend_mutably.rs` keeps.
//
// Three sites here, because rustc applies the chain at three: a return type, a
// method's argument, and a `&mut` written in a statement. Every value is printed
// after the write, so a chain that answered a pointer to the box's own slot
// instead of the box's pointee would write the box rather than the number and
// read differently here.
struct Holder(Box<u32>);
struct Nested(Box<Box<u32>>);

fn lend(b: &mut Box<u32>) -> &mut u32 {
    b
}

fn lend_field(h: &mut Holder) -> &mut u32 {
    &mut h.0
}

fn lend_two(n: &mut Nested) -> &mut u32 {
    &mut n.0
}

fn bump(x: &mut u32) {
    *x += 1;
}

fn main() {
    let mut b = Box::new(10u32);
    let r = lend(&mut b);
    *r += 5;
    println!("{}", *b);

    let mut h = Holder(Box::new(20u32));
    let q = lend_field(&mut h);
    *q += 7;
    bump(&mut h.0);
    println!("{}", h.0);

    let mut n = Nested(Box::new(Box::new(30u32)));
    let s = lend_two(&mut n);
    *s += 2;
    println!("{}", **n.0);
}
