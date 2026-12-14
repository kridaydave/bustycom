// kind = "error"
// code = "E0271"
//
// The binding half of a bound on an associated type: `type Out: Seq<Error bound to u8>;`
// says the type bound to `Out` implements `Seq` *and* binds its `Error` to `u8`.
// `Wrong` implements `Seq` and binds `Error` to `i64`, so the impl that binds
// `Out` to it breaks the promise — rustc's E0271, named by the projection that
// disagrees rather than by the whole obligation.
//
// A row that kept the bound's trait and dropped its bindings would answer "it
// implements `Seq`, fine" and compile this program, which rustc rejects.
// ---
trait Seq {
    type Error;
}

trait Broken {
    type Out: Seq<Error = u8>;
    type Error;
}

struct Wrong;

impl Seq for Wrong {
    type Error = i64;
}

struct B;

impl Broken for B {
    type Out = Wrong;
    type Error = u8;
}

fn main() {
    println!("hi");
}
