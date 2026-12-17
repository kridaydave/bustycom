// kind = "pass"
// stdout = "borrowed len 5\nborrowed starts true\nborrowed ends true\nborrowed chars 532\nowned len 5\nowned empty false\nowned starts true\nowned chars 552\nowned trim 5\n"
// exit = 0
//
// A `Cow<str>` answers the text's own methods, in both halves.
//
// `len`, `starts_with`, `ends_with` and `trim` reach through the `Deref` row
// that targets `str`, which the enum already had. `chars()` did not: the
// `for` head reads that name as a walk of the text, and the head asked the type
// written for text, so a `Cow` was refused as "`chars()` outside a `for` loop"
// although the loop was right there. The head now takes the one dereference the
// method lookup takes — the same step `for c in wrapped.chars()` needs for any
// wrapper whose `Deref` names `str` — and walks the text it hands back.
//
// `chars()` outside a `for` loop stays a refusal this build names (it returns
// no iterator value), so the char sum is taken in a loop's head, where rustc's
// item and this build's walk are the same sequence. The sum is over the scalars,
// so a wrong view of the buffer cannot print the right number by accident.
// ---
use std::borrow::Cow;

fn main() {
    let borrowed: Cow<str> = Cow::Borrowed("hello");
    println!("borrowed len {}", borrowed.len());
    println!("borrowed starts {}", borrowed.starts_with("he"));
    println!("borrowed ends {}", borrowed.ends_with("lo"));
    let mut count = 0;
    for ch in borrowed.chars() {
        count += ch as i32;
    }
    println!("borrowed chars {}", count);

    let owned: Cow<str> = Cow::Owned(String::from("world"));
    println!("owned len {}", owned.len());
    println!("owned empty {}", owned.is_empty());
    println!("owned starts {}", owned.starts_with("wo"));
    let mut ocount = 0;
    for ch in owned.chars() {
        ocount += ch as i32;
    }
    println!("owned chars {}", ocount);
    println!("owned trim {}", owned.trim().len());
}
