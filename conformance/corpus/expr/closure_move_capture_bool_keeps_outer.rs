// kind = "pass"
// stdout = "outer true\ninner true\n"
// exit = 0
//
// A `bool` captured by `move` and read after the closure was built printed
// `outer false` where rustc prints `true`: the zeroed byte is a well-formed `bool`,
// so nothing checked a length or a code and the row could only differ in its bytes.
//
// A `bool` is one byte that must be `0` or `1`, which is why it is its own case
// rather than one more integer: a take that zeroed it produced a valid value.
// ---
fn main() {
    let b = true;
    let f = move || b;
    println!("outer {}", b);
    println!("inner {}", f());
}
