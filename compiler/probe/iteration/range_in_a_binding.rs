// A range kept in a binding is the same iterator the inline form is: `count`,
// `sum` and an explicit `into_iter` all reach the `Iterator` impl `Range` has.
fn main() {
    let inline: i64 = (1..5).sum();
    let counted: usize = (1..5).count();
    println!("{} {}", inline, counted);

    let bound: std::ops::Range<i64> = 1..5;
    let bound_counted: usize = bound.count();
    println!("{}", bound_counted);

    let summed: std::ops::Range<i64> = 1..5;
    let bound_summed: i64 = summed.sum();
    println!("{}", bound_summed);

    let walked: std::ops::Range<i64> = 1..5;
    let bound_walked: i64 = walked.into_iter().sum();
    println!("{}", bound_walked);

    let loose = 1..5i64;
    let loose_counted: usize = loose.count();
    println!("{}", loose_counted);
}
