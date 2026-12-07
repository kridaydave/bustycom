// Unary minus on a `bool`: rustc's E0600.
fn main() {
    let flag = true;
    let negated = -flag;
    println!("{}", negated);
}
