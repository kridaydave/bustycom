// kind = "pass"
// stdout = "true x\n"
// exit = 0
//
// ---
// rustc's `as` accepts the identity cast on the primitive bool and char; the
// cast predicate had no arm for it, so `bool as bool` was E0605.
fn main() {
    let b = true;
    let b2 = b as bool;
    let c = 'x';
    let c2 = c as char;
    println!("{} {}", b2, c2);
}
