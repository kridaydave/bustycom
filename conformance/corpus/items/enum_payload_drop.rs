// kind = "pass"
// stdout = "dropPair\ndropB 4\n--\ndropPair\ndropB 5\n--\nbuilt unit\ndropShape\ndropped unit\nbuilt one\ndropShape\ndropA one\ndropped one\nbuilt both\ndropShape\ndropTwo\ndropA px\ndropB 7\ndropped both\n"
// exit = 0
//
// A dropped enum drops the live variant's payload, once, and after its own
// `Drop::drop` — and a variant that carries nothing drops nothing.
//
// The glue was generated correctly and never reached: `lower_switch` read the
// tag with an eight-byte load (the IR spells the tag `i32`, so the low half of
// the enum's payload came with it) and compared each case against a 32-bit
// immediate, so no case matched and the switch fell to its default. The arms —
// the ones that call the payload's glue — were emitted and never branched to.
//
// What master prints against this: thirteen of these nineteen lines. The enum's
// own `Drop::drop` is there (`dropPair`, `dropShape`) and six payload lines are
// absent — `dropB 4`, `dropB 5`, `dropA one`, `dropTwo`, `dropA px`, `dropB 7`.
// ---
struct A(&'static str);
impl Drop for A {
    fn drop(&mut self) { println!("dropA {}", self.0); }
}
struct B(i64);
impl Drop for B {
    fn drop(&mut self) { println!("dropB {}", self.0); }
}
struct Two { x: A, y: B }
impl Drop for Two {
    fn drop(&mut self) { println!("dropTwo"); }
}

enum Pair { M(B), N(B) }
impl Drop for Pair {
    fn drop(&mut self) { println!("dropPair"); }
}

enum Shape { Unit, One(A), Both(Two) }
impl Drop for Shape {
    fn drop(&mut self) { println!("dropShape"); }
}

fn build(n: i64) -> Shape {
    match n {
        0 => Shape::Unit,
        1 => Shape::One(A("one")),
        2 => Shape::Both(Two { x: A("px"), y: B(7) }),
        _ => Shape::Unit,
    }
}

fn main() {
    {
        let p = Pair::N(B(4));
        let _ = 1;
    }
    println!("--");
    {
        let q = Pair::M(B(5));
        let _ = 1;
    }
    println!("--");
    {
        let s = build(0);
        println!("built unit");
    }
    println!("dropped unit");
    {
        let s = build(1);
        println!("built one");
    }
    println!("dropped one");
    {
        let s = build(2);
        println!("built both");
    }
    println!("dropped both");
}
