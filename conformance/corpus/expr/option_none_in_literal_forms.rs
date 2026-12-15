// kind = "pass"
// stdout = "iflet a some\niflet b none\nelse a got 7\nwhile some turns 0\nwhile none turns 1\n"
// exit = 0
//
// TLDR: `if let`, `let ... else` and `while let` naming `None`, over the one-word
// `Option<&u8>` that a `match` reads wrongly.
//
// The same recognition reached by the other three heads that take a pattern. Each
// one asks "is this value `None`" through the same pattern path a `match` arm does,
// so a bare `None` read as a binding makes `if let None` always true, makes a
// `let None ... else` clause unreachable, and makes `while let None` a loop that
// never ends. Written with both values and a bounded loop, so a wrong answer is a
// wrong line rather than a hang.
// ---
fn main() {
    let seven: u8 = 7;
    let a: Option<&u8> = Some(&seven);
    if let None = a {
        println!("iflet a none");
    } else {
        println!("iflet a some");
    }
    let b: Option<&u8> = None;
    if let None = b {
        println!("iflet b none");
    } else {
        println!("iflet b some");
    }
    let Some(x) = a else {
        println!("else a none");
        return;
    };
    println!("else a got {}", *x);
    let mut w: Option<&u8> = Some(&seven);
    let mut turns: u8 = 0;
    while let None = w {
        turns += 1;
        w = None;
    }
    println!("while some turns {}", turns);
    let mut v: Option<&u8> = None;
    while let None = v {
        turns += 1;
        v = Some(&seven);
    }
    println!("while none turns {}", turns);
}
