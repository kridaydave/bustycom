// kind = "pass"
// stdout = "true 7\nfalse 9\n"
// exit = 0
//
// A `bool` const argument, which is `quote`'s shape: `pub struct HasIterator<const
// B: bool>` named as `HasIterator<true>` in a return position. `true` is a value
// and not a type name, and it reaches the argument list as a keyword — so a front
// end that reads generic arguments by their first token turns it into a type
// called `true` and refuses the signature. The two instantiations answer
// differently on purpose: `B` is read as a value in the method body, so a build
// that answered both from one instantiation prints `true` twice.
// ---
struct Flag<const B: bool> {
    value: u8,
}

trait Marked {
    fn marked(&self) -> bool;
}

impl<const B: bool> Marked for Flag<B> {
    fn marked(&self) -> bool {
        B
    }
}

fn lit() -> Flag<true> {
    Flag { value: 7 }
}

fn unlit() -> Flag<false> {
    Flag { value: 9 }
}

fn main() {
    let on = lit();
    let off = unlit();
    println!("{} {}", on.marked(), on.value);
    println!("{} {}", off.marked(), off.value);
}
