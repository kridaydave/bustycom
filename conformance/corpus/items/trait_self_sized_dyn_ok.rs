// kind = "pass"
// stdout = "8 14 107\n7\n"
// exit = 0
//
// A trait whose declaration restricts methods with `where Self: Sized` stays a
// usable trait object: the restriction is what lets a method be written that only
// makes sense for a concrete type (`fn make(&self) -> Self`) without taking the
// whole trait out of `dyn`. Both sizes appear here — the provided `b` and the
// required `make` are called on `W`, and a `&dyn Gauge` calls only `a`, which is
// the method the restriction leaves in the table.
//
// This is the half that a build excluding those methods from the vtable can break
// silently: drop one from the table without dropping it from the *slot numbering*
// the checker and the backend share, and `d.a()` calls whichever slot moved.
// ---
trait Gauge {
    fn a(&self) -> u64;
    fn b(&self) -> u64
    where
        Self: Sized,
    {
        self.a() + 1
    }
    fn make(&self) -> Self
    where
        Self: Sized;
}

struct W {
    v: u64,
}

impl Gauge for W {
    fn a(&self) -> u64 {
        self.v
    }
    fn make(&self) -> Self {
        W { v: self.v * 2 }
    }
}

fn through_object(d: &dyn Gauge) -> u64 {
    d.a() + 100
}

fn main() {
    let w = W { v: 7 };
    println!("{} {} {}", w.b(), w.make().v, through_object(&w));
    let d: &dyn Gauge = &w;
    println!("{}", d.a());
}
