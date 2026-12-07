// Arithmetic on a type that has no arithmetic: rustc's E0277.
fn main() {
    let flag = true;
    let total = flag + 1;
    println!("{}", total);
}
