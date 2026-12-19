// kind = "error"
// code = "E0308"
//
// Two later uses demand two different types from one `Default::default()`, so the
// binding is settled by whichever comes first and the second use is the mismatch it
// is under rustc: `E0308` at the argument, naming `&mut Vec<u32>` and `&mut
// Vec<String>`.
//
// This is the direction a deferred binding can fail that a missing implementation
// cannot: a rule that takes *any* later use, or that re-infers the binding per use,
// would give one binding two types and compile the program twice over. The refusal
// has to be the second use's, at the line that wrote it.
// ---
fn push_number(into: &mut Vec<u32>) {
    into.push(1);
}

fn push_text(into: &mut Vec<String>) {
    into.push(String::from("a"));
}

fn main() {
    let mut values = Default::default();
    push_number(&mut values);
    push_text(&mut values);
    println!("{}", values.len());
}
