// kind = "pass"
// stdout = "low\nlow\nother\nnone\n"
// exit = 0
//
// An or-pattern whose alternatives are literals inside `Some`, in an arm followed by
// `Some(_)` and `None`: the alternatives bind nothing, so the arm matches two values
// and the later arms take the rest. It is the same shape a `let` refuses as `E0005`.
// ---
fn classify(a: Option<u8>) -> &'static str {
    match a {
        Some(1) | Some(2) => "low",
        Some(_) => "other",
        None => "none",
    }
}

fn main() {
    println!("{}", classify(Some(1)));
    println!("{}", classify(Some(2)));
    println!("{}", classify(Some(7)));
    println!("{}", classify(None));
}
