// kind = "pass"
// stdout = "deep\n4 deep\n4 deep\ndone\n"
// exit = 0
//
// TLDR: the option a nested pattern borrowed is still the same option afterwards, so
// it can be read twice and then dropped.
//
// This is the second reading of `items/nested_pattern_through_ref.rs` on purpose. An
// arm that copies the payload into a local typed by value has two ways to be wrong,
// and they are different failures: if the copy is released where the arm ends, the
// first read after the match is a double free (the sibling row); if it is not
// released, every read is right and the program only leaks, which stdout cannot see.
// Two reads and then the drop is what puts both in front of the exit code — the
// allocator count behind them is `compiler/crates/busty-driver/tests/
// borrowed_nested_pattern.rs`.
// ---
struct P {
    name: String,
    bytes: Vec<u8>,
}

fn main() {
    let o: Option<P> = Some(P { name: String::from("deep"), bytes: vec![1, 2] });
    match &o {
        Some(P { name, .. }) => println!("{name}"),
        None => println!("none"),
    }
    match &o {
        Some(p) => println!("{} {}", p.name.len(), p.name),
        None => println!("none"),
    }
    match &o {
        Some(p) => println!("{} {}", p.name.len(), p.name),
        None => println!("none"),
    }
    println!("done");
}
