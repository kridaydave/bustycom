// kind = "pass"
// stdout = "chain\ndrop chain\nnested\ndrop n.left\ndrop n.right\npair\ndrop p.0\ndrop p.1\nend\n"
// exit = 0
//
// A box owns what it points at and nothing above it runs its body: `Box<Box<D>>`
// frees the outer box, then the inner value's glue, and the body runs once, at the
// end of the chain. A boxed struct's own fields still drop in declaration order,
// and a tuple that holds a box and a value drops both in element order — the
// container is what the order belongs to, however deep the ownership goes.
//
// Gated by a mutant of `82019a771` whose box glue frees the allocation without
// running the pointee's: `drop chain` and both `Inner` fields disappear from the
// output and only the tuple's own `drop p.1` survives, so the chain is what the
// rows here measure rather than the free.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct Inner {
    left: D,
    right: D,
}

fn main() {
    let chain = Box::new(Box::new(D("chain")));
    println!("chain");
    core::mem::drop(chain);
    let nested = Box::new(Inner { left: D("n.left"), right: D("n.right") });
    println!("nested");
    core::mem::drop(nested);
    let pair = (Box::new(D("p.0")), D("p.1"));
    println!("pair");
    core::mem::drop(pair);
    println!("end");
}
