// kind = "pass"
// stdout = "11\n101\n10\nabc\n2 4\nSome(10)\n"
// exit = 0
//
// TLDR: `ref mut x` is a mutable borrow of the matched place, so a write through
// the binding reaches the value the scrutinee names — not a copy of its field.
//
// rustc's default binding mode binds a payload by `&` over a `&` and by `&mut`
// over a `&mut`; an explicit `ref mut` asks for the second of those whatever the
// scrutinee is, and the place has to be one a write may reach. Every line below
// prints what the write left in the place: `s.a` reads 11 after `*x += 10` over a
// `let`, `t.a` reads 101 after the match arm wrote through its binding, and the
// `String` case prints `abc` because `t.push('c')` wrote the field's buffer
// through the borrow rather than into a copy of its three words.
//
// The two spellings are the same binding and both are here: the shorthand
// (`S { ref mut a }`, which reads its mode in front of the field's own name —
// `ref_mut_shorthand_refused.rs` is that reading on its own) and the long form
// (`a: ref mut x`, whose mode belongs behind the colon).
//
// Every shape here is over a bare local, and the two places one can be reached
// through have files of their own: `pattern/ref_mut_field_place_refused.rs` for
// `match w.p { Pair { ref mut n } }` and
// `pattern/ref_mut_nested_field_refused.rs` for a field's own pattern. Both keep
// the name of the refusal they were, because the place a pattern borrows is now
// matched where it is.
//
// The one shape not written here is a `&mut` scrutinee, which makes the same
// binding legal: edition 2024 — which every case is built as — refuses an
// explicit `ref` or `ref mut` inside an implicitly borrowing pattern, so
// `match &mut w { S { ref mut a } => … }` is the 2024 migration error in rustc,
// and `expr/match_ref_mut_payload.rs` covers the binding that shape asks for.
// ---
struct S {
    a: i32,
    b: i32,
}

struct Text {
    text: String,
}

enum E {
    A { n: i32 },
    B,
}

fn main() {
    let mut s = S { a: 1, b: 2 };
    let S { ref mut a, .. } = s;
    *a += 10;
    println!("{}", s.a);

    let mut t = S { a: 100, b: 0 };
    match t {
        S { a: ref mut x, .. } => *x += 1,
    }
    println!("{}", t.a);

    let mut e = E::A { n: 5 };
    if let E::A { n: ref mut v } = e {
        *v *= 2;
    }
    match e {
        E::A { n } => println!("{}", n),
        E::B => println!("b"),
    }

    let mut owned = Text { text: String::from("ab") };
    let Text { text: ref mut t } = owned;
    t.push('c');
    println!("{}", owned.text);

    let mut pair = (1, 2);
    let (ref mut x, ref mut y) = pair;
    *x += 1;
    *y += 2;
    println!("{} {}", pair.0, pair.1);

    let mut o = Some(7);
    if let Some(ref mut v) = o {
        *v += 3;
    }
    println!("{:?}", o);
}
