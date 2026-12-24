//! `&*` on a `String` the expression built — clap_builder's
//! `builder/value_hint.rs:76` (`match &*s.to_ascii_lowercase()`). The text view is
//! read through the temporary's own buffer, in a `match` scrutinee, in a `let`
//! initialiser, as a call argument and as a method receiver; a loop that builds a
//! fresh lowercased `String` every round reads the view inside the window the string
//! lives and prints the length rustc prints.

fn digits(hint: &str) -> u8 {
    match &*hint.to_ascii_lowercase() {
        "file" => 1,
        "dir" => 2,
        "url" => 3,
        _ => 0,
    }
}

fn length(s: &str) -> usize {
    let lower = &*s.to_ascii_lowercase();
    lower.len()
}

fn take(s: &str) -> usize {
    s.len()
}

fn main() {
    println!("{} {} {}", digits("FILE"), digits("Dir"), digits("nope"));
    println!("{}", length("AbCd"));
    println!("{}", take(&*String::from("AbCd").to_ascii_lowercase()));
    println!("{}", (&*String::from("AbCd").to_ascii_lowercase()).len());
    let mut round = 0;
    let mut total = 0;
    while round < 40 {
        total += (&*format!("ab{}", round).to_ascii_lowercase()).len();
        round += 1;
    }
    println!("{}", total);
}
