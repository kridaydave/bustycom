// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// An `Option` whose payload owns a block. `Option<Box<u32>>` was a refusal while the
// element rows a sequence may hold and the payload rows an `Option` may hold were one
// list: a pointer's row is the pointer — one word, nothing released — while a `Box`'s
// is a block the `Some`/`None` tag releases on one branch and not the other.
//
// The payload list is now the reading it meant rather than a list of names: a box
// leaves its address's null word unused, so the option of one *is* that word and the
// tag is the niche every other one-word payload already reads — `None` writes the
// null, `Some` writes the box, and the drop site releases it exactly once. What the
// case pins is that a payload that owns a block is released, not leaked and not freed
// twice (`option_of_a_boxed_object_dropped_with_its_container.rs` walks the same
// shape under valgrind), and that `*b` still reads the value through the box.
// ---
fn main() {
    let o: Option<Box<u32>> = Some(Box::new(5));
    match o {
        Some(b) => println!("{}", *b),
        None => println!("none"),
    }
}
