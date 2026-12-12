// kind = "pass"
// stdout = "2\n4\n6\n4\n"
// exit = 0
//
// A chain rooted at an array literal rather than a name: `[1, 2, 3].iter().map(..)`
// builds its vectors without a name to read the element from, so the open literal used
// to reach codegen as `Vec<{integer}>` and the program was answered with `BUSTY001`.
// The `f64` in the second half is the other fallback leaf: `{float}` settles on `f64`.
// ---
fn main() {
    let v = [1, 2, 3].iter().map(|x| x * 2).collect::<Vec<i32>>();
    for x in v {
        println!("{}", x);
    }
    let mut sum = 0.0;
    for f in [1.5, 2.5].into_iter() {
        sum += f;
    }
    println!("{}", sum);
}
