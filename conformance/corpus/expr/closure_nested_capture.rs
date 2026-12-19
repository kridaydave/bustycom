// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A closure inside a closure that captures the outer closure's capture: rustc
// reads the name out of the parent's environment — the parent captured it from
// *its* body, so the value is a field of that environment and the inner closure's
// environment is filled from that field. A name the parent does not itself hold,
// one only a further-out closure captured, is one the parent captures in turn.
// ---
fn main() {
    let n = 1;
    let outer = |x: i64| {
        let inner = |y: i64| y + n;
        x + inner(1)
    };
    println!("{}", outer(3));
}
