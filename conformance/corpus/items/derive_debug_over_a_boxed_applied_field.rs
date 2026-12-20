// kind = "pass"
// stdout = "Holder(Inner { name: \"a\", n: 1 })\nHolder(\n    Inner {\n        name: \"a\",\n        n: 1,\n    },\n)\n1\nNamed { boxed: Inner { name: \"b\", n: 2 } }\nNamed {\n    boxed: Inner {\n        name: \"b\",\n        n: 2,\n    },\n}\nTexty(\"c\")\n\"c\"\n"
// exit = 0
//
// `#[derive(Debug)]` over a `Box` of an applied type — csv 1.4.0's
// `src/error.rs:19:10`, `pub struct Error(Box<ErrorKind>)`, which was `E0507
// cannot move out of `*self.0` which is behind a reference` where rustc builds
// and prints.
//
// rustc's derive writes `&self.field` and never `*self.field`, so a boxed pointee
// is printed through `Box`'s forwarding `Debug` on the place. This walk read the
// pointee out of the box instead, which is a move out of storage a `&self`
// receiver only borrows.
//
// The neighbours are the narrowing: a named pointee (`Box<Inner>`) and an applied
// one (`Box<String>`), each under both `{:?}` and `{:#?}`, and each box read again
// afterwards — a fix that moved the value out would show up as a later error
// rather than as a different line here.
// ---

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
