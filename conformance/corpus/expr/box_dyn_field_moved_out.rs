// kind = "pass"
// stdout = "drop tail\n1\n3\n4\nend\n"
// exit = 0
//
// An owning trait object moved out of a temporary, and the temporary released
// afterwards. `holder().of_dyn` moves the `Box<dyn E>` out of a struct whose other
// field owns a destructor, so the *struct* is what gets emptied — which is only
// sound because an emptied trait object's glue reads its data word before its
// table (`Statement::Inert`'s zeroes name no allocation and no table).
//
// `two().b` is the same move with a second `Box<dyn E>` beside it that nothing
// takes: that one is released, once. The last line is the niche'd option —
// `Option<Box<dyn E>>` zeroed is `None`, and its payload's release must not run.
//
// This is the multi-caller proof for `cut_from_place`'s `Ty::Dyn { owned: true }`
// arm: every one of these lines was a refusal before it, and a build that zeroed
// the slot without the glue's null branch would call a null table here.
// ---
trait E {
    fn n(&self) -> i64;
}

struct X(i64);

impl E for X {
    fn n(&self) -> i64 {
        self.0
    }
}

struct Noisy(&'static str);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct Holder {
    of_dyn: Box<dyn E>,
    tail: Noisy,
}

struct Two {
    a: Box<dyn E>,
    b: Box<dyn E>,
}

fn holder() -> Holder {
    Holder { of_dyn: Box::new(X(1)), tail: Noisy("tail") }
}

fn two() -> Two {
    Two { a: Box::new(X(2)), b: Box::new(X(3)) }
}

fn main() {
    let moved = holder().of_dyn;
    println!("{}", moved.n());
    let t = two().b;
    println!("{}", t.n());
    let opt: Option<Box<dyn E>> = Some(Box::new(X(4)));
    let held = opt;
    println!("{}", held.unwrap().n());
    println!("end");
}
