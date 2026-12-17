// kind = "pass"
// stdout = "range bound\nrange refused\nrange refused none\nliteral bound\nliteral refused\nborrowed bound\nborrowed refused\npair 1\npair refused\npair refused\n4 in\n44 out\n9 in\n"
// exit = 0
//
// A `let … else` whose pattern is a `Some` payload with a *test* in it: a range,
// a literal, the same range through a borrowed option, and a tuple inside `Ok`.
// Every `else` clause here runs on its own failure edge, so the clause's output
// is the proof that the fail block is a block the pattern's tests branch into
// rather than one the lowerer filled and left without a terminator.
//
// The parent-shaped pattern is the one that finds it: a payload test puts the
// pattern on `TPat::OptionNested`, whose lowering switches away to its own
// binding block, and the clause was then lowered in a fresh block no test
// branched to while the real fail block — a `then`/`else` target of the tag
// switch and of every payload test — stayed empty. That is
// `BUSTY001: MIR block N of def M has no terminator`, which this case failed with
// for every one of these shapes, references or not. `let Some(x) = o else` did
// not: a payload that is only a binding has no test, and `let 0..=9 = … else` did
// not either, because the range sat at the top of the pattern where the failure
// edge was the lowerer's current block already.
// ---
fn range(o: Option<i32>) -> &'static str {
    let Some(0..=9) = o else {
        return match o {
            Some(_) => "range refused",
            None => "range refused none",
        };
    };
    "range bound"
}

fn literal(o: Option<i32>) -> &'static str {
    let Some(5) = o else {
        return "literal refused";
    };
    "literal bound"
}

fn borrowed(o: Option<i32>) -> &'static str {
    let r = &o;
    let Some(0..=9) = r else {
        return "borrowed refused";
    };
    "borrowed bound"
}

fn pair(r: Result<(i32, i32), i32>) -> String {
    let Ok((a, 0..=9)) = r else {
        return String::from("pair refused");
    };
    format!("pair {a}")
}

fn main() {
    println!("{}", range(Some(5)));
    println!("{}", range(Some(50)));
    println!("{}", range(None));
    println!("{}", literal(Some(5)));
    println!("{}", literal(Some(6)));
    println!("{}", borrowed(Some(7)));
    println!("{}", borrowed(Some(70)));
    println!("{}", pair(Ok((1, 2))));
    println!("{}", pair(Ok((3, 30))));
    println!("{}", pair(Err(1)));
    for n in [4, 44, 9] {
        let Some(0..=9) = Some(n) else {
            println!("{n} out");
            continue;
        };
        println!("{n} in");
    }
}
