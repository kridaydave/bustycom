// kind = "pass"
// stdout = "3\n12\n"
// exit = 0
//
// A reference to a function item, called: `let f = &g::<u8>; f(3)`.
//
// rustc's `&F: Fn` reaches the item by dereferencing the reference, and its
// answer is the item's own call. This build refused the program with `E0618`
// ("expected function, found `&fn item `fn(u8) -> u8 {g}`") because the call
// door knew a closure, a function pointer and a function item as callees and
// had no reading for a reference to one — a refusal of a program rustc accepts.
// The written instantiation is the shape the turbofish guard is most careful
// about, so both a generic item and a plain one are here: `&g::<u8>` records
// the argument and `&add_one` writes none, and each reads as the one item it
// names, whose address is known where the call is checked.
// ---
fn g<T>(x: T) -> T {
    x
}

fn add_one(x: u8) -> u8 {
    x + 1
}

fn main() {
    let f = &g::<u8>;
    println!("{}", f(3));
    let h = &add_one;
    println!("{}", h(11));
}
