// kind = "pass"
// stdout = "3\ntrue\n"
// exit = 0
//
// A type parameter in an array's element slot. `[T; 2]` is the same element slot a
// `Vec` has, with a length beside it, and it was skipped for the same reason: the
// walk had arms for the parameter, the applied type and the reference, and an arm
// for each container was added only when a case needed one. Two element types —
// `i64` and `bool` — are instantiated here so the arm is the substitution rather
// than one lucky shape.
// ---
fn take_arr<T: Copy>(xs: [T; 2]) -> T { xs[0] }

fn main() {
    println!("{}", take_arr([3i64, 4]));
    println!("{}", take_arr([true, false]));
}
