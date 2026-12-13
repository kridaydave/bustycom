// kind = "pass"
// stdout = "false true\nfalse\n"
// exit = 0
//
// A range built at the call with an element nothing has settled, asked whether it
// contains a number. The call instantiates `contains`'s `&T` parameter at that
// open element, and the argument is what says the element is an `i32`. The same
// range through a local, and the same question twice, because the answer has to
// come from the range and not from the first text that settled it.
// A bare type parameter in the parameter position instead refused this with a
// mismatch against `&i32` — the shape that regressed after `295af993` and is
// pinned here rather than described in another case's prose.
// ---
fn main() {
    let bound = 3;
    println!("{} {}", (1..=bound).contains(&4), (1..=bound).contains(&2));
    let r = 1..=3;
    println!("{}", r.contains(&4));
}
