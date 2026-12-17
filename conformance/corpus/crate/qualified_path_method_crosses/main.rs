// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// The fully-qualified spelling of the same call: `<str as helper::Simple>::simple
// ("FooBar")` names the implementing type and the trait. This build refused it as
// `cannot find method or associated constant `simple` in trait `Simple`` — the
// question a name the declaration carries and whose signature it does not is not
// the question `E0576` asks.
//
// The call is the dependency's own `impl Simple for str`, written as the receiver
// its method declares.
// ---
fn main() {
    println!("{}", <str as helper::Simple>::simple("FooBar"));
}
