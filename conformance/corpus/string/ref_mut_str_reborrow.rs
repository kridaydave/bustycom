// kind = "pass"
// stdout = "abcd\nabcd\n8 abcd\n"
// exit = 0
// ---
// A `&mut str` lent as a `&str`. The two are the same two words and only the
// mutability word differs, so rustc reborrows rather than refusing: the `let` holds
// the shared view, a `&str` parameter takes the same borrow, and the `&mut str` is
// still readable afterwards because nothing wrote through it.
//
// This is the direction the `&mut T` → `&T` reborrow already covered for other
// types, and the position that has to answer it is `expect` — the check every
// expression meets its expected type through — not the coercion list, which is only
// reached once the check has passed.
fn show(x: &str) -> usize {
    println!("{}", x);
    x.len()
}

fn shout(s: &mut String) -> usize {
    let r: &mut str = s;
    let q: &str = r;
    println!("{}", q);
    show(r) + q.len()
}

fn main() {
    let mut s = String::from("abcd");
    let n = shout(&mut s);
    println!("{} {}", n, s);
}
