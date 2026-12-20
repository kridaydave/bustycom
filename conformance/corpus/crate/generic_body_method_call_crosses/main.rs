// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// A call to a **method of a type** inside a generic body, called across a crate
// boundary. `self.helper(x)` is in almost every body a real crate writes, and the
// image publishes such a method as a `method <ty> <name>` row rather than as a `fn`
// under the crate root — which is why it is a third kind of callee beside `bound`
// (a trait declaration's row, no `DefId`) and `call` (a free function's path).
//
// The method declares a type parameter of its own, so the record carries the
// argument it was checked at as a template call does.
// ---
fn main() {
    let pair = helper::Pair(3);
    println!("{}", helper::relay::<u64>(&pair, 9));
}
