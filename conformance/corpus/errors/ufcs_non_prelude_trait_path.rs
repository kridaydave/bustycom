// kind = "error"
// code = "E0433"
//
// `Borrow` is not in rustc's prelude, so a bare `Borrow::borrow` names nothing:
// the trait has to be imported. The prelude is the whole gate on a bare trait
// name in a call path, and `std::borrow::Borrow` is not part of it — rustc says
// `cannot find type `Borrow` in this scope` and this build must keep refusing
// the name rather than reaching the trait the module carries.
// ---
fn main() {
    let s = String::from("hi");
    let r: &String = Borrow::borrow(&s);
    println!("{}", r);
}
