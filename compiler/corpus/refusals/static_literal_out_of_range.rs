// A literal that does not fit the declared type is `BUSTY003` at the `static`, the
// same refusal a `const` of the same shape gets.
static C: i8 = 300;

fn main() {
    println!("{}", C);
}
