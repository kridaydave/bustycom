// kind = "pass"
// stdout = "msg hello\ncode 7\nend\nnested in\ne\n6\ncode 3\n"
// exit = 0
//
// `match *self` where `self` is a reference: the scrutinee is a place behind a
// borrow, and a match that takes nothing out of it reads it where it lies.
// rustc's default binding mode leaves the place the place, `ref` bindings take
// the field's own address, and a `Copy` payload binds by value from it. This is
// how `csv 1.4.0` writes `Display for DeserializeErrorKind`
// (`src/deserializer.rs:694`), and it is what stops the crate after the two
// conversions above.
//
// This build refused every such read by name, so the whole shape was missing.
// The read is now allowed and the question "does an arm take anything" is asked
// once the arms are checked — a bare path in a pattern is a unit variant or a
// binding until resolution sees the type (`End =>` below is the variant), so the
// arms cannot be asked first. A match that binds a non-`Copy` payload by value
// still takes it, and `errors/match_deref_moving_a_payload.rs` pins that refusal.
//
// `Kind::Code(n)` binds a `u8` by value — a copy, not a move — which is why that
// row prints rather than being narrowed out with the moving ones.
// ---
use std::fmt;

enum Kind {
    Message(String),
    Code(u8),
    End,
    Nested(Box<Inner>),
}

struct Inner {
    text: String,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Kind::Message(ref msg) => write!(f, "msg {}", msg),
            Kind::Code(n) => write!(f, "code {}", n),
            Kind::End => write!(f, "end"),
            Kind::Nested(ref inner) => write!(f, "nested {}", inner.text),
        }
    }
}

fn label(k: &Kind) -> &'static str {
    match *k {
        Kind::Message(_) => "m",
        Kind::Code(_) => "c",
        Kind::End => "e",
        Kind::Nested(_) => "n",
    }
}

fn main() {
    let k = Kind::Message(String::from("hello"));
    println!("{}", k);
    println!("{}", Kind::Code(7));
    println!("{}", Kind::End);
    println!("{}", Kind::Nested(Box::new(Inner { text: String::from("in") })));
    println!("{}", label(&Kind::End));
    let k2 = Kind::Code(3);
    let twice = match *&k2 {
        Kind::Code(ref n) => *n * 2,
        _ => 0,
    };
    println!("{}", twice);
    println!("{}", k2);
}
