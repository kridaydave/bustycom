// kind = "pass"
// stdout = "negative true\nmatched\n5\n"
// exit = 0
//
// A `#[cfg]` in front of a struct pattern's field decides whether that field is
// written at all, exactly as it does in front of a struct literal's initializer and
// in front of a match arm. `proc-macro2` writes one `Literal` field twice for this
// reason — `#[cfg(wrap_proc_macro)] inner: crate::imp::Literal::Fallback(literal)`
// beside `#[cfg(not(wrap_proc_macro))] inner: literal` — and a build that kept both
// arms bound the field twice.
//
// Two directions, because the two ways of getting it wrong fail differently:
//
// * `describe` is the shape the crate is written in. Keeping both fields is `E0025`
//   (the field bound twice, loud), and keeping only the gated-out one names a field
//   `Literal` does not have — so the only build that compiles here is the judging
//   one. The `#[cfg(all())]` arm is the other half: a `#[cfg]` that holds keeps its
//   field, so the answer cannot become "a field with a `#[cfg]` is dropped".
//
// * `quiet` is the direction with no loud failure at all: `a` is matched against `9`
//   and gated out, `b` against its real value. A build that keeps the gated field
//   prints `no` — a plausible answer from a program that no longer means what it
//   says — which is why the case asserts the value and not only that it compiled.
//
// `inert` is the neighbouring fact that keeps the judgement narrow: a lint level on a
// pattern field is the one attribute family that changes nothing where it stands, so it
// is carried and dropped rather than refused — the attribute that is *not* inert is
// `pattern_field_attribute_repr_refused.rs`.
//
// rustc 1.99.0 accepts this program and prints `negative true`, `matched` then `5`.
// ---
struct Literal {
    repr: String,
    negative: bool,
}

enum Imp {
    Fallback(Literal),
    Compiler,
}

fn describe(imp: Imp) -> String {
    match imp {
        Imp::Fallback(Literal {
            #[cfg(any())]
            negative: a_binding_no_host_can_reach,
            #[cfg(all())]
            repr: repr,
            negative,
        }) => {
            let _ = negative;
            repr
        }
        Imp::Compiler => "compiler".to_owned(),
    }
}

struct Pair {
    a: u8,
    b: u8,
}

fn quiet(pair: Pair) -> &'static str {
    match pair {
        Pair {
            #[cfg(any())]
            a: 9u8,
            #[cfg(all())]
            b: 0u8,
            ..
        } => "matched",
        _ => "no",
    }
}

fn inert(pair: Pair) -> u8 {
    match pair {
        Pair {
            #[allow(unused_variables)]
            a,
            ..
        } => a,
    }
}

fn main() {
    let literal = Literal { repr: "negative".to_owned(), negative: true };
    println!("{} true", describe(Imp::Fallback(literal)));
    println!("{}", quiet(Pair { a: 1, b: 0 }));
    println!("{}", inert(Pair { a: 5, b: 0 }));
}
