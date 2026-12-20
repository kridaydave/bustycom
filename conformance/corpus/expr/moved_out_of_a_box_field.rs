// kind = "pass"
// stdout = "false\n3\nio\ntrue\nfield\ndouble\nfirst second\n"
// exit = 0
//
// ---
// A box gives its value away wherever the box is reached from, not only when the
// star is the first projection: `*w.0` where `w` owns a `Box<T>` field, and
// `**d.0` where the field is a `Box<Box<T>>`. rustc moves the pointee out and
// deallocates the box; the parent keeps everything the move did not take, and
// its release steps over the emptied slot instead of freeing the same block.
//
// `Error` is csv 1.4.0's own shape (`src/error.rs`): `into_kind(self) -> Kind`
// is `*self.0`, and `is_io_error(&self)` is `matches!(*self.0, Kind::Other)`,
// which reads the place where it lies because its patterns take nothing out.
// The last line is the sibling test: after `*p.0` leaves, `p.1` still drops —
// a compiler that emptied the whole parent would print the same line and leak,
// so valgrind on this binary pins the difference.
enum Kind {
    Io(String),
    Other,
}

struct Error(Box<Kind>);

impl Error {
    fn new(kind: Kind) -> Error {
        Error(Box::new(kind))
    }

    fn kind(&self) -> &Kind {
        &self.0
    }

    fn into_kind(self) -> Kind {
        *self.0
    }

    fn is_io_error(&self) -> bool {
        matches!(*self.0, Kind::Other)
    }
}

struct Owned(Box<String>);
struct Double(Box<Box<String>>);
struct Pair(Box<String>, String);

fn into_text(o: Owned) -> String {
    *o.0
}

fn into_nested(d: Double) -> String {
    **d.0
}

fn text_of(kind: Kind) -> String {
    match kind {
        Kind::Io(text) => text,
        Kind::Other => String::from("other"),
    }
}

fn main() {
    let e = Error::new(Kind::Io(String::from("io")));
    println!("{}", e.is_io_error());
    let borrowed = match e.kind() {
        Kind::Io(text) => text.len(),
        Kind::Other => 0,
    };
    println!("{}", borrowed + 1);
    println!("{}", text_of(e.into_kind()));
    println!("{}", Error::new(Kind::Other).is_io_error());
    println!("{}", into_text(Owned(Box::new(String::from("field")))));
    println!("{}", into_nested(Double(Box::new(Box::new(String::from("double"))))));
    let p = Pair(Box::new(String::from("first")), String::from("second"));
    let a = *p.0;
    println!("{} {}", a, p.1);
}
