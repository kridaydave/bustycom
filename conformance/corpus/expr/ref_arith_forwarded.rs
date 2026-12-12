// kind = "pass"
// stdout = "2 3 5 4 1 4\n"
// exit = 0
//
// rustc forwards an arithmetic operator through one reference — `Add<i32> for &i32`
// and `Add<&i32> for i32` — so a compound assignment on a borrowed operand reads
// through it, and `r + 1` does the same. The referent is read, so the answer is the
// value's own type, and a pair of borrows is forwarded too. Both sides borrowed is one
// shape rustc runs, and refusing it would have been a diagnostic that lies about the
// program.
// ---
fn main() {
    let y = 2;
    let mut t = 0;
    t += &y;
    let r = &y;
    let a = r + 1;
    let b = 3 + r;
    let c = r * 2;
    let d = r - 1;
    let e = r + r;
    println!("{} {} {} {} {} {}", t, a, b, c, d, e);
}
