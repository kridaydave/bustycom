// kind = "pass"
// stdout = "5 4\n"
// exit = 0
//
// A lifetime-generic trait names its own associated type in a method's return
// position, written the fully-qualified way: `<Self as Reader<'de>>::Out`. The
// lifetime argument on the trait segment is the one thing that used to keep this
// from parsing — the type reader refused *any* argument list on the qualifying
// trait, so the whole `Result<_, <Self as Reader<'de>>::Error>` signature block of
// a trait like serde's `Deserializer<'de>` was rejected before it could be read.
//
// This build erases lifetimes, and the projection keys on the trait's def and the
// `Self` type, not on the lifetime, so `<Self as Reader<'de>>::Out` is the same
// projection as `<Self as Reader>::Out`. Two impls with different bodies prove the
// projection still resolves per-impl at the call site (`5` from `Len`, `4` from
// `Doubler` on a shorter input) rather than collapsing to one answer.
//
// A type-argument projection (`<Self as Carrier<u8>>::Item`) is a different shape:
// dropping a *type* argument would resolve the projection against the wrong
// instantiation, so only lifetime arguments are erased here. The applied spelling
// is carried whole and selects the impl its arguments name — see
// `crate/qualified_assoc_application.rs`, which reads it through two impls of one
// trait for one type.
// ---
trait Reader<'de> {
    type Out;
    fn read(&self, s: &'de str) -> <Self as Reader<'de>>::Out;
}

struct Len;

impl<'de> Reader<'de> for Len {
    type Out = i64;
    fn read(&self, s: &'de str) -> i64 {
        s.len() as i64
    }
}

struct Doubler;

impl<'de> Reader<'de> for Doubler {
    type Out = i64;
    fn read(&self, s: &'de str) -> i64 {
        (s.len() * 2) as i64
    }
}

fn main() {
    let a = Len;
    let b = Doubler;
    println!("{} {}", a.read("hello"), b.read("ab"));
}
