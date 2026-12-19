// `join` over a sequence that has no place of its own — clap_builder's
// `self.val_names.iter().map(|n| format!("<{n}>")).collect::<Vec<_>>().join(delim)`
// (`src/builder/arg.rs:4635`). The join reads every element's bytes where they
// sit, so a value that is a call's answer is spilled into a temporary local
// first, and the local lives exactly as long as the join does.
fn main() {
    let names = [1u32, 22, 333];
    println!("{}", names.iter().map(|n| format!("<{n}>")).collect::<Vec<_>>().join(", "));

    // A bound vector is a place and reads as it always did, before and after.
    let bound: Vec<String> = vec![String::from("a"), String::from("b")];
    println!("{} {}", bound.join("-"), bound.len());

    // An empty sequence joins to the empty string, and the separator is evaluated
    // whether or not an element is.
    let empty: Vec<String> = Vec::new();
    println!("[{}]", empty.join(","));

    // A filtered chain's answer, and a `&str` element's own join.
    println!("{}", names.iter().filter(|n| **n > 9).map(|n| n.to_string()).collect::<Vec<_>>().join("+"));

    // The spilled sequence is dropped with the statement: the same call written
    // twice reads two different temporaries and prints the same text.
    println!("{} {}", names.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(""), names.len());
}
