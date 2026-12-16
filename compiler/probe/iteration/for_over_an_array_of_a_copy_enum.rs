// `for suit in [Suit::Clubs, Suit::Spades]` over an array by value whose element **is**
// `Copy`. rustc prints `clubs spades true`.
//
// This refuses with a sentence that is not true of the program:
//
//   BUSTY002: a `for` loop over an array by value whose element (`Suit`) is not `Copy`:
//   this build moves a vector's elements out, not an array's is not implemented in this build
//
// `Suit` derives `Copy`, and this build honours that everywhere else — the two reads of one
// binding at the bottom of `main` compile and print, exactly as rustc does. So the array
// arm's own test for the element's `Copy` marker does not see a derived one, and the reason
// it prints points at the wrong thing. A refusal that names the wrong cause is worse than a
// refusal that names none, because the next reader fixes the program instead of the
// compiler. The `[u8; 3]` shape beside this program refuses with a different, accurate
// sentence, which is how the two arms are told apart.
#[derive(Clone, Copy)]
enum Suit {
    Clubs,
    Diamonds,
    Hearts,
    Spades,
}

fn main() {
    for suit in [Suit::Clubs, Suit::Diamonds, Suit::Hearts, Suit::Spades] {
        println!("{}", matches!(suit, Suit::Clubs | Suit::Spades));
    }

    let suits = [Suit::Clubs, Suit::Spades];
    for suit in &suits {
        println!("{}", matches!(*suit, Suit::Clubs | Suit::Spades));
    }

    let first = Suit::Clubs;
    let second = first;
    println!("{}", matches!(first, Suit::Clubs) && matches!(second, Suit::Clubs));
}
