// kind = "pass"
// stdout = "hello tail\n6 4\n4\n5\n8\nequal\nhello\n"
// exit = 0
//
// `include_str!` folds a file beside the invoking source to a `&'static str` in
// every expression position a crate writes it in: a binding, a call's argument,
// an array element, a `*` operand, a comparison's left side, the tail of a
// nested block.
// The two files differ only in the trailing newline, so the lengths 6 and 4 are
// the file bytes and not a rewritten text.
// ---
fn len_of(s: &str) -> usize {
    s.len()
}

fn main() {
    let line = include_str!("../docs/line.rs");
    let tail = include_str!("../docs/tail.rs");
    println!("{} {}", line.trim(), tail);
    println!("{} {}", line.len(), tail.len());
    println!("{}", len_of(include_str!("../docs/tail.rs")));
    let pair = [include_str!("../docs/tail.rs"), "!"];
    println!("{}", pair[0].len() + pair[1].len());
    let doubled = include_str!("../docs/tail.rs").len() * 2;
    println!("{}", doubled);
    if include_str!("../docs/tail.rs") == "tail" {
        println!("equal");
    }
    {
        println!("{}", include_str!("../docs/line.rs").trim());
    }
}
