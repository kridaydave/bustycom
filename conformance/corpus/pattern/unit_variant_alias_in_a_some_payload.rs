// kind = "pass"
// stdout = "0 0 7\n"
// exit = 0
//
// A unit variant under another name, one level in: `N` is `E::A`, and a `Some`
// payload naming it is a pattern against `E::A` rather than a binding that takes
// whatever `Some` holds. Read as a binding this build printed `99` here where
// rustc takes the fallthrough, and `105` for the tuple payload — a wrong arm with
// no diagnostic, in the same `Some(...)` fast path that also read `Some(None)`
// as a binding over a payload that is not an option.
//
// The third line is the pair: the alias still matches when the payload *is* that
// variant, so the fix is a classification and not a refusal.
// ---
enum E {
    A,
    B(u8),
}

use E::A as N;

fn main() {
    let o: Option<E> = Some(E::B(4));
    let single = match o {
        Some(N) => 99,
        _ => 0,
    };
    let ot: Option<(E, u8)> = Some((E::B(5), 6));
    let tuple = match ot {
        Some((N, k)) => 99 + k as i32,
        _ => 0,
    };
    let a: Option<E> = Some(E::A);
    let hit = match a {
        Some(N) => 7,
        _ => 0,
    };
    println!("{single} {tuple} {hit}");
}
