// `#[derive(Debug)]` over a `Box` of an applied type — csv 1.4.0's
// `src/error.rs:19:10`, `pub struct Error(Box<ErrorKind>)`, which was
// `E0507 cannot move out of `*self.0` which is behind a reference` where rustc
// builds and prints.
//
// rustc's derive writes `&self.field` and never `*self.field`: a boxed pointee is
// printed through `Box`'s forwarding `Debug` on the *place*. The walk here read
// the pointee out instead, which is a move out of storage the `&self` receiver only
// borrows — legal in a `Debug` body for nothing that owns a buffer.
//
// The neighbours are the narrowing. `Holder(Box<Inner>)` is a named pointee and
// `Texty(Box<String>)` an applied one; both must print, both under `{:?}` and
// `{:#?}`, and each box is read again afterwards so a fix that moved the value out
// would be a later error rather than a different line.

#[derive(Debug)]
struct Inner {
    name: String,
    n: i64,
}

#[derive(Debug)]
struct Holder(Box<Inner>);

#[derive(Debug)]
struct Named {
    boxed: Box<Inner>,
}

#[derive(Debug)]
struct Texty(Box<String>);

fn main() {
    let h = Holder(Box::new(Inner { name: String::from("a"), n: 1 }));
    println!("{:?}", h);
    println!("{:#?}", h);
    println!("{}", h.0.n);

    let n = Named { boxed: Box::new(Inner { name: String::from("b"), n: 2 }) };
    println!("{:?}", n);
    println!("{:#?}", n);

    let t = Texty(Box::new(String::from("c")));
    println!("{:?}", t);
    println!("{:?}", t.0);
}
