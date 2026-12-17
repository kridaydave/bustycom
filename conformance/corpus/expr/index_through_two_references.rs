// kind = "pass"
// stdout = "20 10\n"
// exit = 0
//
// // An index through a reference to a reference. `inner[1]` on a `&&Vec<i32>` is
// // `(**inner)[1]`, the same walk a field name makes, and `(*outer)[0]` is one
// // explicit dereference of the same chain. The refusal this row replaces was
// // `only an array, a slice and a vector have an index` naming a `&Vec`, which rustc
// // indexes through.
// ---
fn main() {
    let nums = vec![10, 20];
    let outer = &nums;
    let inner = &outer;
    println!("{} {}", inner[1], (*outer)[0]);
}
