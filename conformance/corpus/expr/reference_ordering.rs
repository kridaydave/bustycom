// kind = "pass"
// stdout = "true true true false\n"
// exit = 0
// ---
// `PartialOrd for &T` compares the pointees, so a reference ordering is a value
// ordering: two `i64`s of different values order the way the numbers do, whichever
// side the reference is on, and a reference is `>=` itself. The last answer is
// the same pair in the other direction, so a comparison that ordered addresses
// would be right for one pair and wrong for the other in every run.
fn main() {
    let a: i64 = 5;
    let b: i64 = 3;
    println!("{} {} {} {}", &a > &b, &b < &a, &a >= &a, &b >= &a);
}
