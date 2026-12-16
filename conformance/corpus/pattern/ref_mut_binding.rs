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
// Every field is bound through the long form (`a: ref mut x`). The shorthand
// (`S { ref mut a }`) is the same binding and the checker reads it, but this
// build's fast pattern parser reads the field name before the mode and declines
// that body, so `syn` parses it and the differential test over the corpus would
// record a refusal rather than the binding this case is about.
//
// Two shapes are not written here, each for a reason of its own. A `&mut`
// scrutinee makes the same binding legal, but edition 2024 — which every case is
// built as — refuses an explicit `ref` or `ref mut` inside an implicitly
// borrowing pattern, so `match &mut w { S { ref mut a } => … }` is the 2024
// migration error in rustc; `expr/match_ref_mut_payload.rs` covers the binding
// that shape asks for. And a `ref mut` inside a field's own pattern
// (`W { p: Pair { ref mut n } }`) is refused by name: this build matches such a
// field through a copy.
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
    let S { a: ref mut x, .. } = s;
    *x += 10;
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
