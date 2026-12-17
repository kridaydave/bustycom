// The `block` fragment specifier matches one `{ … }` group and hands it back.
// `syn`'s `return_impl_trait!` is `$v:vis … $body:block`, so a transcriber that
// writes the body it was given is the shape that matters; an expression block
// carrying statements is what a real one carries.
macro_rules! run {
    ($body:block) => { $body };
}
pub fn main() {
    let a = run!({ 3 });
    let b = run!({ let x = 4; x * 2 });
    println!("{}", a + b);
}
