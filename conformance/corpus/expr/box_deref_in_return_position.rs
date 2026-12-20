// kind = "pass"
// stdout = "io true false\n11 two\nsealed 6\nsealed sealed\n"
// exit = 0
//
// ---
// A return position is rustc's deref-coercion site: `&Box<T>` answers a `&T`
// declared return type, through `Box`'s own `Deref`. csv 1.4.0 is the shape —
// `fn kind(&self) -> &ErrorKind { &self.0 }` over a `Box<ErrorKind>` field — and
// it refused here while the `let` site (`borrow/let_deref_coercion_chain.rs`)
// and the argument site (`expr/deref_coercion_at_an_argument.rs`) already walked
// the chain. The refusal the same rule must keep is
// `errors/return_deref_unreachable_target.rs`.
//
// Every binding below is printed through the reference the return handed back, so
// a rule that answered the caller the uncoerced `&Box<T>` — one word of pointer
// where the boxed field's own place was wanted — reads differently here rather
// than merely compiling.
use std::ops::Deref;

enum Kind {
    Io,
    Other(u32),
}

struct Error(Box<Kind>);

impl Error {
    // The crate's own shape: a field holding a `Box`, answered as the bare type.
    fn kind(&self) -> &Kind {
        &self.0
    }

    fn is_io(&self) -> bool {
        match self.kind() {
            Kind::Io => true,
            Kind::Other(_) => false,
        }
    }
}

struct Nested(Box<Box<u32>>);

impl Nested {
    // `&Box<Box<T>>` coerces twice: rustc's chain is the whole dereference
    // sequence, not one step of it.
    fn innermost(&self) -> &u32 {
        &self.0
    }
}

struct Label {
    text: String,
}

impl Deref for Label {
    type Target = String;
    fn deref(&self) -> &String {
        &self.text
    }
}

struct Sheet {
    label: Label,
}

impl Sheet {
    // A `Deref` impl the crate declares is a step of the same chain, so the
    // answer is the `&String` the impl returns and not the `&Label`.
    fn name(&self) -> &String {
        &self.label
    }

    // A `return` expression is that same site, not only a body's tail.
    fn stated(&self) -> &String {
        return &self.label;
    }

    // A match arm is a return position too: each arm's value is coerced.
    fn either(&self, which: u32) -> &String {
        match which {
            0 => self.name(),
            _ => &self.label,
        }
    }
}


fn main() {
    let io = Error(Box::new(Kind::Io));
    let other = Error(Box::new(Kind::Other(9)));
    println!("io {} {}", io.is_io(), other.is_io());

    let nested = Nested(Box::new(Box::new(11u32)));
    let boxed = Box::new(String::from("two"));
    let text: &str = &boxed;
    println!("{} {}", nested.innermost(), text);

    let sheet = Sheet { label: Label { text: String::from("sealed") } };
    println!("{} {}", sheet.name(), sheet.name().len());
    println!("{} {}", sheet.stated(), sheet.either(3));
}
