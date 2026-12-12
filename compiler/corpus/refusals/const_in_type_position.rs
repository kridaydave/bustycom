// The type-slot half: a constant is a name in the value namespace, so where a
// type belongs the answer is rustc's E0573 and not the E0425 an undeclared type
// gets.
const C: u8 = 1;

fn f(_x: C) {}

fn main() {
    f(0);
}
