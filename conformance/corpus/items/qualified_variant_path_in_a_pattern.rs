// kind = "pass"
// stdout = "call 12\nleaf\n"
// exit = 0
//
// A variant pattern may be written with the whole path to the enum, not only with one
// name-qualified segment: rustc reads `syntax::expr::Kind::Call(n)` against a
// `syntax::expr::Kind` scrutinee the same way it reads `Kind::Call(n)`. This build
// resolved the qualifier and then refused any path of more than two segments by name,
// which stopped `proc-macro2` at `src/fallback.rs:116:24` —
// `inner: crate::imp::Literal::Fallback(literal)` inside a `#[cfg(wrap_proc_macro)]`
// pattern.
//
// The guard was the whole refusal: the qualifier had already been resolved to the
// scrutinee's own enum (and a qualifier naming a *different* enum was already refused
// as a mismatch, which stays — `a_qualified_variant_pattern_of_another_enum_refused`),
// so the segments past it were only more path. The expression side already accepted
// them: `syntax::expr::Kind::Call(12)` in the `let` below is the same path in a value.
//
// The second arm is the unit variant of the same enum by its full path, so a build that
// accepted only the qualified *tuple* form fails here rather than silently.
//
// rustc 1.99.0 accepts this program and prints `call 12` then `leaf`.
// ---
mod syntax {
    pub mod expr {
        pub enum Kind {
            Call(u8),
            Leaf,
        }
    }
}

fn main() {
    let kind = syntax::expr::Kind::Call(12);
    match kind {
        syntax::expr::Kind::Call(n) => println!("call {}", n),
        syntax::expr::Kind::Leaf => println!("leaf"),
    }
    let other = syntax::expr::Kind::Leaf;
    match other {
        syntax::expr::Kind::Call(n) => println!("call {}", n),
        syntax::expr::Kind::Leaf => println!("leaf"),
    }
}
