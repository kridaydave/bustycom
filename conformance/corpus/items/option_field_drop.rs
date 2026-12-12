// kind = "pass"
// stdout = "held 9\nnone 8\nvariant\ntuple 7\nown\nmoved 5\ndropD 5\nafter move\nlocal\nreturned\ndropD 6\ndropD 7\ndropOwn\ndropD 4\ndropD 3\ndropD 2\ndropD 1\n"
// exit = 0
//
// An `Option` releases its payload wherever it is held — a struct field, a variant
// field, a tuple element — once, when the tag says there is one, and not at all for
// `None`. A payload taken out of a field by a pattern is a move: it is dropped once,
// by the binding that took it, and the field it left drops nothing.
//
// On master the field-held shapes released nothing at all: `needs_glue` answered false
// for every `Option`, so a struct, enum or tuple whose field was an option was
// glue-free and the payload was never released — the four drops `dropD 4`, `dropD 3`,
// `dropD 2`, `dropD 1` are the four this case adds. A payload moved out of a field
// (a `match` whose arm binds the payload by name) already dropped once and still
// must: the field is left empty when the payload leaves it, so the struct's own glue
// finds nothing.
// ---
struct D(u32);
impl Drop for D { fn drop(&mut self) { println!("dropD {}", self.0); } }
struct Held { inner: Option<D>, tag: u8 }
struct Own { inner: Option<D> }
impl Drop for Own { fn drop(&mut self) { println!("dropOwn"); } }
enum One { Only(Option<D>) }
fn by_value() -> Option<D> { Some(D(6)) }
fn main() {
    let h = Held { inner: Some(D(1)), tag: 9 };
    println!("held {}", h.tag);
    let n = Held { inner: None, tag: 8 };
    println!("none {}", n.tag);
    let o = One::Only(Some(D(2)));
    println!("variant");
    let t: (Option<D>, u8) = (Some(D(3)), 7);
    println!("tuple {}", t.1);
    let w = Own { inner: Some(D(4)) };
    println!("own");
    let m = Held { inner: Some(D(5)), tag: 5 };
    match m.inner { Some(x) => println!("moved {}", x.0), None => println!("empty") }
    println!("after move");
    let local: Option<D> = Some(D(7));
    println!("local");
    let returned = by_value();
    println!("returned");
}
