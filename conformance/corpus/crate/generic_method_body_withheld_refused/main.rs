// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// The other half of `generic_method_row_crosses`: a generic trait method's
// carried body is instantiated at the dependent's type. The body is a `for`
// loop over the method's own type parameter, which used to be withheld by name
// as `a `for` loop over `{type parameter}``; the generic trait method carries
// now and prints rustc's bytes.
// ---
fn main() {
    let mut s = helper::S(1);
    s.extend(core::iter::once(3u8));
    println!("{}", s.0);
}
