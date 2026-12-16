// kind = "pass"
// stdout = "5 5 7 8\n"
// exit = 0
//
// TLDR: a `ref` bound to a place borrows that place, so the place is still whole
// after the match — and the borrow names the field rather than a copy that is
// released at the end of the statement.
//
// A build that matched `w.p` through a copy emptied the field when it took the
// copy (`w.p.s` then read 0 where rustc reads 5) and left the `ref` naming the
// copy: the `String`'s buffer was the copy's to release at the end of the `let`,
// so the borrow was a name for freed storage. Reading the field after the match
// is the witness, and reading it *through* the borrow is the other half: both
// `r.len()` and `w.p.s.len()` are the same 5.
//
// The `Vec` field is the same shape one type over: `r[0]` reads the field's
// buffer, which the copy path had already emptied.
// ---
struct Pair {
    s: String,
}

struct Held {
    v: Vec<i32>,
}

struct W {
    p: Pair,
    h: Held,
}

fn main() {
    let w = W { p: Pair { s: String::from("hello") }, h: Held { v: vec![7, 8] } };
    let r: &String = match w.p {
        Pair { s: ref v } => v,
    };
    let rv: &Vec<i32> = match w {
        W { h: Held { v: ref x }, .. } => x,
    };
    println!("{} {} {} {}", r.len(), w.p.s.len(), rv[0], w.h.v[1]);
}
