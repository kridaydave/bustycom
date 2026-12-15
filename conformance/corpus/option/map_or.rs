// kind = "pass"
// stdout = "default some\ndefault none\n2 7\nx!\nd\n"
// exit = 0
// ---
// `Option::map_or(d, f)` is `f(payload)` where the option holds one and `d` where it
// does not — and `d` is a **value**: rustc evaluates it before the call, whether or
// not the option has a payload, which is the whole difference from `map_or_else`.
// The first two lines are that guarantee: `note` prints in both calls, and the values
// that follow show which arm answered.
//
// The payload is passed as the option holds it: a `&u8` from `slice::get` goes in as
// the reference (not its pointee, and not copied out of the option), and an owned
// `String` is moved in, so the answer's buffer is the only owner when the closure
// returns.
fn note(tag: &str) -> u64 {
    println!("default {tag}");
    7
}

fn main() {
    let s = [1u8, 2, 3];
    let a = s.get(1).map_or(note("some"), |b| *b as u64);
    let b = s.get(9).map_or(note("none"), |c| *c as u64);
    println!("{} {}", a, b);

    let o: Option<String> = Some(String::from("x"));
    println!("{}", o.map_or(String::from("d"), |s| s + "!"));
    let n: Option<String> = None;
    println!("{}", n.map_or(String::from("d"), |s| s + "!"));
}
