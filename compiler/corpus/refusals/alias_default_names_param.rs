// A default on a type-alias parameter that names another parameter of the alias:
// rustc substitutes the argument the use wrote, this build refuses it by name.
type Pair<T, U = T> = (T, U);

fn main() {
    let p: Pair<i64> = (1, 2);
    println!("{} {}", p.0, p.1);
}
