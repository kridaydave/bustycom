// kind = "pass"
// stdout = "0 a\n1 nl\n2 b\n1\nnine\nseven taken\nother [kept]\nnamed seven [held]\nnamed other [later]\n"
// exit = 0
//
// A literal inside a nested pattern. `Some((_, '\n'))` is a tuple pattern one
// level under a `Some`, and the literal is what the arm tests — the shape
// `proc-macro2`'s `cooked_string` writes for every escape it recognises. This build
// answered a payload tuple only when every element was a name or a `_`, and refused
// the rest with `a nested pattern`, although the same field-as-pattern machinery
// answered `E::A((_, 2))` for an enum variant and `(a, 2)` at the top level.
//
// The last two lines are the row a lowering that empties the option as it tests
// gets wrong: `Some((_, 7))` does not match `8`, so the arm after it must still see
// the payload's own buffer. Read `other [kept]` as "the value survived a failed
// test", and `seven taken` as "the wildcard element's buffer was released once".
// ---
fn main() {
    let text = "a\nb";
    let mut it = text.char_indices();
    let mut last = 0;
    while let Some((i, c)) = it.next() {
        match c {
            '\n' => {
                println!("{} nl", i);
                last = i;
            }
            _ => println!("{} {}", i, c),
        }
    }
    println!("{}", last);
    let nine = Some((String::from("wide"), 9));
    match nine {
        Some((_, 7 | 8)) => println!("small"),
        Some((_, 9)) => println!("nine"),
        _ => println!("none"),
    }
    let taken = Some((String::from("gone"), 7));
    match taken {
        Some((_, 7)) => println!("seven taken"),
        Some((s, _)) => println!("other [{}]", s),
        _ => println!("none"),
    }
    let kept = Some((String::from("kept"), 8));
    match kept {
        Some((_, 7)) => println!("seven"),
        Some((s, _)) => println!("other [{}]", s),
        _ => println!("none"),
    }
    let named = Some((String::from("held"), 7));
    match named {
        Some((s, 7)) => println!("named seven [{}]", s),
        Some((s, _)) => println!("named other [{}]", s),
        _ => println!("named none"),
    }
    let moved = Some((String::from("later"), 8));
    match moved {
        Some((s, 7)) => println!("named seven [{}]", s),
        Some((s, _)) => println!("named other [{}]", s),
        _ => println!("named none"),
    }
}
