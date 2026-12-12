// kind = "pass"
// stdout = "named\ndrop n.a\ndrop n.b\ndrop n.c\ntupled\ndrop t.0\ndrop t.1\ndrop t.2\nmixed\ndrop m.boxed\ndrop m.plain\nend\n"
// exit = 0
//
// A struct's fields drop in declaration order, whether they are named fields, a
// tuple's elements, or a mix of a boxed value and an owned one. The order is the
// layout's, not the reverse of the bindings the way locals are: a container that
// released its fields backwards would run every body here in the wrong order and
// each body's name is what shows it.
//
// Gated by a mutant of `82019a771` whose field loop runs in reverse: every row
// below prints its fields backwards and this case goes red, which is what says
// the order in the header is the declaration's and not whatever the walk happens
// to emit.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct Named {
    a: D,
    b: D,
    c: D,
}

struct Tupled(D, D, D);

struct Mixed {
    boxed: Box<D>,
    plain: D,
}

fn main() {
    let n = Named { a: D("n.a"), b: D("n.b"), c: D("n.c") };
    println!("named");
    core::mem::drop(n);
    let t = Tupled(D("t.0"), D("t.1"), D("t.2"));
    println!("tupled");
    core::mem::drop(t);
    let m = Mixed { boxed: Box::new(D("m.boxed")), plain: D("m.plain") };
    println!("mixed");
    core::mem::drop(m);
    println!("end");
}
