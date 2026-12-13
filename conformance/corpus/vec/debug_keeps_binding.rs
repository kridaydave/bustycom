// kind = "pass"
// stdout = "[1, 2]\n2\n[Small { x: 1, y: true }, Small { x: 2, y: false }]\n2\n[1, 2, 3]\nSome(3)\n2\n[Small { x: 1, y: true }, Small { x: 2, y: false }] 2\n2 [1, 2]\n"
// exit = 0
//
// TLDR: a `{:?}` borrows its argument; printing a vector leaves the binding whole.
//
// The format argument was lowered through the move path, which for a buffer is
// `MoveVec`: it emptied the binding it read. The program printed the vector and
// then saw a length of 0 — no error, no warning, just a value that had left the
// variable it was printed from. rustc borrows the argument and the binding is
// untouched, which is what a print statement has to do.
//
// The `len` after each print is the assertion: it is read from the same binding
// the `{:?}` read, so a move that is invisible in the output shows up here. The
// element case is the same shape one level up — a `Vec<Small>` is a buffer whose
// elements the loop reads — and the temporary `vec![1, 2, 3]` is the other side
// of the same rule: a value the statement built is released once its bytes are
// out, so releasing it must not be the binding's path doing it.
//
// The last two lines put the `{:?}` and a method on the same binding in one
// format call, in both orders: the argument list is lowered before anything is
// printed, so a move in the first argument left the second one reading an
// emptied vector — `println!("{:?} {}", v, v.len())` printed `0` where rustc
// prints the real length.
// ---
#[derive(Debug)]
struct Small {
    x: i32,
    y: bool,
}

fn main() {
    let s = vec![1i32, 2];
    println!("{:?}", s);
    println!("{}", s.len());
    let v = vec![Small { x: 1, y: true }, Small { x: 2, y: false }];
    println!("{:?}", v);
    println!("{}", v.len());
    println!("{:?}", vec![1i32, 2, 3]);
    println!("{:?}", Some(3));
    println!("{}", v.len());
    println!("{:?} {}", v, v.len());
    println!("{} {:?}", s.len(), s);
}
