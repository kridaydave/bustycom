// A `let` clause on the right of `||`. rustc refuses the shape outright (its
// "`||` operators are not supported in let chain conditions") and this build has
// no `||` chain at all, so the clause is refused by name rather than lowered as
// the `&&` chain it is not.
fn main() {
    let o: Option<i64> = Some(1);
    if let Some(x) = o || x > 2 {
        println!("{x}");
    }
}
