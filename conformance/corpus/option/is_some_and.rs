// kind = "pass"
// stdout = "true false\nfalse\ntrue false\nfalse\ntrue false false\ntrue\n"
// exit = 0
// ---
// `Option::is_some_and(f)` is `f(payload)` where the option holds one and `false`
// where it does not. The first two lines are one `Option<u8>` asked twice — a
// `Copy` payload is not moved, so asking again is legal — and the third is the
// `None` arm, where the predicate never runs.
//
// The fourth and fifth lines are the reference receiver proc-macro2's
// `chars.peek().is_some_and(|&ch| ..)` writes: the closure sees the `&char` the
// option holds, and `note_bool` only prints where there is a payload to print —
// `is_some_and` short-circuits rather than calling the predicate and discarding
// its answer.
//
// The last two lines are the borrowed payload `slice::get` answers, whose
// predicate takes `&u8` by name, and an owned `String` payload: it moves into the
// closure, which is why the option is not asked a second time.
fn note_bool(ch: &char) -> bool {
    println!("ask {ch}");
    true
}

fn is_big(x: &u8) -> bool {
    *x > 100
}

fn main() {
    let o: Option<u8> = Some(1);
    println!("{} {}", o.is_some_and(|x| x == 1), o.is_some_and(|x| x == 2));
    let n: Option<u8> = None;
    println!("{}", n.is_some_and(|x| x == 1));

    let c = 'x';
    let r: Option<&char> = Some(&c);
    let none: Option<&char> = None;
    println!("{} {}", r.is_some_and(|&ch| ch == 'x'), none.is_some_and(|&ch| ch == 'x'));
    println!("{}", none.is_some_and(note_bool));

    let s = [200u8, 1];
    println!("{} {} {}", s.get(0).is_some_and(is_big), s.get(1).is_some_and(is_big), s.get(9).is_some_and(is_big));

    let text: Option<String> = Some(String::from("ab"));
    println!("{}", text.is_some_and(|v| v.len() == 2));
}
