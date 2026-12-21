// kind = "pass"
// stdout = "before 5\nafter 5\ninner 15\n"
// exit = 0
//
// A read taken before the capture and again after it: the one before printed `5`
// on both arms and the one after printed `after 0` where rustc prints `after 5`.
//
// The pair is the diagnosis and not a repeat of the integer case. A read that is
// right before the closure was built and wrong after it cannot be a broken load of
// the value — it is the place being emptied at the capture, and this is the case
// that shows the emptying happened at the closure rather than at the binding's
// definition. It is also the shape a reader who doubts the defect will write first.
// ---
fn main() {
    let n = 5u64;
    println!("before {}", n);
    let f = move || n * 3;
    println!("after {}", n);
    println!("inner {}", f());
}
