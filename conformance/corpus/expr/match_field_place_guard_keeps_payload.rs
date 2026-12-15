// kind = "pass"
// stdout = "abcd 5\nab 6\n"
// exit = 0
//
// A guard that comes out false must leave the value for the arm below it, and the
// arm that follows binds a second copy of the same payload out of the same field.
// Both copies then reach the frame's exit, which freed one buffer twice —
// `free(): double free detected in tcache 2` — on the reading that the first
// arm's binding was still owned. rustc moves a payload out of the scrutinee in the
// arm that runs and no other, so the refused arm's binding is handed back: emptied
// without being released, and the field keeps the value the next arm reads.
//
// The first `match` takes the arm whose guard is false; the second takes the arm
// whose guard holds, so both edges of the guard are pinned, and each prints the
// sibling field after the match.
// ---
struct S {
    v: Option<String>,
    n: u64,
}

fn main() {
    let s = S { v: Some(String::from("abcd")), n: 5 };
    let n = match s.v {
        Some(x) if x.len() > 100 => String::from("long"),
        Some(x) => x,
        None => String::from("none"),
    };
    println!("{} {}", n, s.n);
    let t = S { v: Some(String::from("ab")), n: 6 };
    let m = match t.v {
        Some(x) if x.len() > 1 => x,
        Some(y) => y,
        None => String::from("none"),
    };
    println!("{} {}", m, t.n);
}
