// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// A trait a dependency declares, named as the qualifier of its own method:
// `helper::Simple::simple("FooBar")` is rustc's UFCS call, and the receiver
// argument is what settles `Self`. This build found the trait and refused the
// item — `no function or associated item named `simple` found for trait
// `Simple`` — because a dependency's declaration carries its members by name and
// not their signatures, so nothing answered for the method's receiver.
//
// The body that runs is the one the dependency compiled: `impl Simple for str`
// is the row its image carries, and it is the same row the method spelling
// `"FooBar".simple()` dispatches through.
// ---
fn main() {
    println!("{}", helper::Simple::simple("FooBar"));
}
