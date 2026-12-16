// kind = "pass"
// stdout = "3 1 2 \nby name true false\nby name false true\nin place true false\nin place false true\n10 20 borrowed 10 20\n6 6\n"
// exit = 0
//
// `for x in [A, B]` over an array by value: rustc's `IntoIterator for [T; N]`, which
// binds each element in declaration order and leaves a `Copy` array usable afterwards.
// The enum is the half a scalar-only test missed: `Suit` is `Copy` because it derives
// it, and the arm that used to refuse here asked the element's *shape* rather than the
// move rules, so it called a derived `Copy` not `Copy` and said so on a program rustc
// compiles. An array of an enum is also how the per-variant loop is written.
// ---
#[derive(Clone, Copy)]
enum Suit {
    Clubs,
    Spades,
}

fn main() {
    for n in [3u8, 1, 2] {
        print!("{} ", n);
    }
    print!("\n");

    let suits = [Suit::Clubs, Suit::Spades];
    for suit in suits {
        println!("by name {} {}", matches!(suit, Suit::Clubs), matches!(suit, Suit::Spades));
    }
    for suit in [Suit::Clubs, Suit::Spades] {
        println!("in place {} {}", matches!(suit, Suit::Clubs), matches!(suit, Suit::Spades));
    }

    // The borrowing form is unchanged: `&arr` binds `&T`, and the array it read is
    // still the program's afterwards.
    let numbers = [10u8, 20];
    for n in &numbers {
        print!("{} ", *n);
    }
    println!("borrowed {} {}", numbers[0], numbers[1]);

    // A `Copy` array iterated by value keeps its elements: each turn took a copy.
    let again = [1u8, 2, 3];
    let mut first = 0;
    for n in again {
        first += n as u32;
    }
    let mut second = 0;
    for n in again {
        second += n as u32;
    }
    println!("{} {}", first, second);
}
