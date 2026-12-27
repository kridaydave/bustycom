// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A borrow taken in a call argument ends with that statement: after
// `touch(&mut e.p);`, moving `e.p` in the next statement is legal. The borrow is
// not stored in a `let`, so it is not alive into the next statement. syn writes
// `Path::parse_rest(input, &mut expr.path, true)?;` followed by moving
// `expr.path`.
// ---
struct P {
    segs: Vec<u32>,
}

struct E {
    p: P,
}

fn touch(input: &mut P) {
    input.segs.push(3);
}

fn take(p: P) -> usize {
    p.segs.len()
}

fn main() {
    let mut e = E { p: P { segs: vec![1, 2] } };
    touch(&mut e.p);
    println!("{}", take(e.p));
}
