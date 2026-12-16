// kind = "pass"
// stdout = "two 1\nsingle 1\nthree 3\nat 4 4\nother 1\nlet 1\niflet 1\nunpeeled 8 9\n"
// exit = 0
//
// A written `&` pattern over a scrutinee that is *itself* a reference. The match
// and `let` lowerings read a scrutinee through the layers rustc's default binding
// mode peels, and a written `&` names its own layer rather than having it peeled
// for it: pre-pushing every layer and then letting the `&` consume the whole run
// matched one layer too deep, so a `&&usize` was read as the `usize` it points at.
// The binding then held a number where its type says a reference, and the next
// read through it dereferenced that number — a segfault on a program that
// compiles, printing nothing at all.
//
// So the case reads every binding's *value* instead of only checking that it does
// not crash: `named @ &v` prints both the name's own two words and the pointee, the
// three-deep shape is one layer further than the two-deep one, `&&3` proves the
// literal test reads the same layer the binding does, and the tuple at the end
// pins that a `&` inside an `Option` payload is unchanged by the same rule.
//
// All three heads are here — `match`, `let` and `if let` — because they are two
// call sites of one lowering (`let` and `match` ask the pattern for its own
// depth) and only the match shape was ever written.
// ---
fn main() {
    let x: usize = 1;
    let px: &usize = &x;
    let r = &px;
    match r {
        &&v => println!("two {}", v),
    }
    match r {
        &w => println!("single {}", *w),
    }
    let three: usize = 3;
    let p3: &usize = &three;
    let pp3 = &p3;
    let ppp3 = &pp3;
    match ppp3 {
        &&&v => println!("three {}", v),
    }
    let four: usize = 4;
    let p4: &usize = &four;
    let r4 = &p4;
    match r4 {
        named @ &v => println!("at {} {}", **named, v),
    }
    match r {
        &&3 => println!("literal three"),
        &&n => println!("other {}", n),
    }
    let &&let_bound = r;
    println!("let {}", let_bound);
    if let &&v = r {
        println!("iflet {}", v);
    }
    let eight: usize = 8;
    let nine: i64 = 9;
    let pair: (usize, i64) = (eight, nine);
    match Some(&pair) {
        Some(&(a, b)) => println!("unpeeled {} {}", a, b),
        None => println!("none"),
    }
}
