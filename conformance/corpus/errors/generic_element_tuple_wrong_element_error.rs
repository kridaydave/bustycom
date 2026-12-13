// kind = "error"
// code = "E0308"
// ---
//
// The guard on the rule above: the members are unified, so two elements the program
// wrote are still an error. A `Vec<(u8, u8)>` where the callee declared
// `Vec<(i32, u8)>` must be rejected, and with rustc's own code — a tail that accepted
// any two tuples would compile this and print `1`.
fn take(v: Vec<(i32, u8)>) -> usize {
    v.len()
}

fn main() {
    let v = vec![(1u8, 2u8)];
    println!("{}", take(v));
}
