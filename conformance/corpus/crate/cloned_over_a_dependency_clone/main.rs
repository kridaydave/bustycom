// kind = "pass"
// stdout = "3 4\norig 3 4\nnone\n"
// exit = 0
//
// `cloned` over an `Option<&T>` whose `T` is a dependency's type. The item's
// `Clone` is another crate's body, so the adapter has to ask the same question a
// direct `item.clone()` asks across that boundary — the impl row, and the body it
// names — instead of copying the pointee's bytes out of the address the option
// holds. The original keeps its own value, which is what the middle row reads.
// ---
use shapes::Position;

fn main() {
    let held = Some(Position::new(3, 4));
    let owned: Option<Position> = held.as_ref().cloned();
    match &owned {
        Some(item) => println!("{} {}", item.byte, item.line),
        None => println!("none"),
    }
    match &held {
        Some(item) => println!("orig {} {}", item.byte, item.line),
        None => println!("none"),
    }
    let empty: Option<Position> = None;
    let nothing: Option<Position> = empty.as_ref().cloned();
    println!("{}", if nothing.is_none() { "none" } else { "some" });
}
