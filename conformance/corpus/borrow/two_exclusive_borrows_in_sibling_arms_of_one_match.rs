// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `proc-macro2`'s `cooked_c_string` shape, reduced: two `&mut chars` written as
// arguments of two different calls in two arms of one `match`, inside a `while let`.
// Each call returns before the other arm's loan is taken, so the loans are
// sequential — rustc runs this, and this build refused it with E0499 at the second
// `&mut chars` until the statement a loan belongs to stopped standing in for its
// region (`af97e47`). The arms are alternatives, so a loan in one has no path to the
// other; the loan's last use is the call it is written into.
// ---
fn bs_x(chars: &mut std::str::CharIndices) -> usize {
    chars.next().map(|(i, _)| i).unwrap_or(0)
}
fn bs_u(chars: &mut std::str::CharIndices) -> char {
    chars.next().map(|(_, c)| c).unwrap_or('a')
}
fn main() {
    let mut chars = "xua".char_indices();
    let mut out = 0usize;
    while let Some((i, ch)) = chars.next() {
        match ch {
            'x' => { out += bs_x(&mut chars); }
            'u' => { if bs_u(&mut chars) == 'a' { break; } }
            _ => {}
        }
        if i > 9 { break; }
    }
    println!("{}", out);
}
