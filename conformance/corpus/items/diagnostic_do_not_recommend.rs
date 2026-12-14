// kind = "pass"
// stdout = "42\n84\n37\n"
// exit = 0
//
// `#[diagnostic::do_not_recommend]` withholds one note from a *failed bound's*
// diagnostic: rustc stops suggesting the annotated impl. It decides nothing about
// the program, so a compiler that has its own diagnostics accepts it and compiles
// the same code — which is what this row pins.
//
// The attribute sits on all three places a crate writes it: an `impl` block
// (serde_core's three sites are all this shape), a trait's default method, and a
// struct's field. Every value printed is one the attribute cannot reach: the
// impl's own answer, the default method's arithmetic, and a field read.
//
// A build that refused the attribute wrote `BUSTY002 … this attribute of the
// `diagnostic` namespace` here and compiled nothing, so the row fails without the
// fix rather than passing on a neighbour's behaviour.
// ---
trait Greet {
    fn greet(&self) -> u64;

    #[diagnostic::do_not_recommend]
    fn twice(&self) -> u64 {
        self.greet() * 2
    }
}

struct Unit;

#[diagnostic::do_not_recommend]
impl Greet for Unit {
    fn greet(&self) -> u64 {
        42
    }
}

struct Holder {
    #[diagnostic::do_not_recommend]
    v: u64,
}

fn main() {
    println!("{}", Unit.greet());
    println!("{}", Unit.twice());
    println!("{}", Holder { v: 37 }.v);
}
