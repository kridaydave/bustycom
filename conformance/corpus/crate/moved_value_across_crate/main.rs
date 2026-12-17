// kind = "error"
// code = "E0382"
// notes = "`BUST-772`'s control, and the reason the image's bit is a *fact* and not a guess: a type the dependency declares without `Copy` is still moved by its first read in the dependent. A build that answered by treating every foreign struct as copyable — the cheap way to make the `Span` cases pass — accepts this program, which rustc refuses at the second read. `shapes::Owned` is the sibling of the `Copy` `shapes::Span` in the same dependency, so the two cases differ in exactly the type's own declaration."
// ---
fn main() {
    let owned = shapes::Owned::make();
    let first = owned;
    let second = owned;
    let _ = (first, second);
}
