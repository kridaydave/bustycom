// kind = "pass"
// stdout = "Nothing\nJust(7)\ntrue\n"
// exit = 0
//
// The marked variant of a **generic** enum, which is where the path a derive
// spells matters: `Maybe<T>::Nothing` is not an expression — the parser reads `<`
// as a comparison — and the arguments have to come from the impl's return type
// with the enum named bare. The monomorphic rows above pass under either
// spelling, so this row is the one that holds the fix.
//
// The payload variant beside the mark is constructed and printed too, so a mark
// answered by a path that only resolves when the enum has one shape fails here
// rather than passing.
// ---
#[derive(Debug, Default, PartialEq)]
enum Maybe<T> {
    #[default]
    Nothing,
    Just(T),
}

fn main() {
    let empty: Maybe<u8> = Maybe::default();
    let full: Maybe<u8> = Maybe::Just(7);
    let marked: Maybe<u8> = Maybe::Nothing;
    println!("{:?}", empty);
    println!("{:?}", full);
    println!("{}", empty == marked);
}
