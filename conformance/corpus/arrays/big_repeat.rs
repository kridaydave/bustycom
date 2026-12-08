// kind = "pass"
// stdout = "0\n"
// exit = 0
// ---
// A ten-thousand-element repeat: the array is filled in a loop, so codegen does
// not depend on the length. Building it with one `insertvalue` per element named
// the whole array type each time and did not finish.
fn main() {
    let a: [i64; 10000] = [0; 10000];
    println!("{}", a[9999] + a[0]);
}
