// kind = "pass"
// stdout = "i32 five\niflet five\nletelse five\ninline five\nu8 seven\nchar x\nbool yes\ni64 minus three\nu64 in range\nmut nine\nbound 5\ndone\n"
// exit = 0
// ---
//
// A literal pattern over a reference matches what the reference names: rustc's
// default binding mode reads `&i32` through, so `match r { 5 => … }` compares an
// `i32` and not an address. Every arm below is that one question asked of a
// different scalar, and the three statement forms ask it through different call
// sites — `match`, `if let` and `let … else`.
//
// This build answered `E0308 expected &i32, found integer` on the first arm: the
// checker's `pattern_pointee` had no `Ty::PrimRef` arm while the lowering already
// emitted the deref projection for that shape, so the two disagreed about the same
// reference. The binding arm at the end is the control — a bare name over a
// reference binds the reference itself, never the pointee.
//
// A float is not here on purpose: `match f { 1.5 => … }` is refused whether `f` is
// an `f64` or a `&f64`, because a float literal pattern is a surface this build
// does not implement at all. What the reference fix settles is that both spellings
// give the same answer.
fn main() {
    let n = 5i32;
    let r = &n;
    match r {
        5 => println!("i32 five"),
        _ => println!("i32 other"),
    }
    if let 5 = r {
        println!("iflet five");
    } else {
        println!("iflet other");
    }
    let 5 = r else {
        println!("letelse other");
        return;
    };
    println!("letelse five");
    match &n {
        5 => println!("inline five"),
        _ => println!("inline other"),
    }

    let byte: u8 = 7;
    match &byte {
        7 => println!("u8 seven"),
        _ => println!("u8 other"),
    }

    let letter = 'x';
    match &letter {
        'x' => println!("char x"),
        _ => println!("char other"),
    }

    let flag = true;
    match &flag {
        false => println!("bool no"),
        true => println!("bool yes"),
    }

    let negative: i64 = -3;
    match &negative {
        -3 => println!("i64 minus three"),
        _ => println!("i64 other"),
    }

    let big: u64 = 4_000_000_000;
    match &big {
        1_000..=5_000_000_000 => println!("u64 in range"),
        _ => println!("u64 out"),
    }

    let mut mutable = 9i32;
    let borrow = &mut mutable;
    match borrow {
        9 => println!("mut nine"),
        _ => println!("mut other"),
    }

    let name: &i32 = match r { bound => bound };
    println!("bound {}", *name);

    println!("done");
}
