// kind = "pass"
// stdout = "1 2 0\n4\n4\n4\n150\n"
// exit = 0
//
// `&*` on a `String` built inline — clap_builder's `builder/value_hint.rs:76`
// (`match &*s.to_ascii_lowercase()`) — is a deref coercion through `Deref<Target =
// str>` on a temporary. The view points into the temporary's buffer and is read
// inside the window the string lives: a match scrutinee, a `let` initialiser, a
// call argument and a method receiver. Before this landed the shape was refused as
// "a borrow of a temporary (the temporary-lifetime rule)".
// ---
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
