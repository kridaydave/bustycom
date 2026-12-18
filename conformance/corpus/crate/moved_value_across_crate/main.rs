// kind = "error"
// code = "E0382"
// notes = "`BUST-772`'s control, and the reason a foreign `Copy` has to be a *fact* and not a guess: a type the dependency declares without `Copy` is still moved by its first read in the dependent. A build that answered by treating every foreign struct as copyable — the cheap way to make the two `run` cases beside this one pass — accepts this program, which rustc refuses at the second read. `shapes::Owned` is the sibling of the `Copy` `shapes::Span` in the same dependency, so the three cases differ in exactly the type's own declaration."
// ---
fn main() {
    let owned = shapes::Owned::make();
    let first = owned;
    let second = owned;
    let _ = (first, second);
}
