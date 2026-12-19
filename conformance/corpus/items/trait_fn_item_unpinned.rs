// kind = "error"
// code = "E0790"
// ---
// A trait's associated function read as a value where nothing names the
// implementing type. `Into::into` stands for one function per `Self`, and this
// binding says neither `Self` nor the trait's argument, so there is no function to
// take the address of — rustc's E0790, which is its answer for the bare name
// whether or not the declaration wrote a receiver (`From::from`, `Clone::clone`
// alone are the same diagnostic).
//
// rustc can still accept a program shaped like this when a later call settles the
// types; this build settles a use where the name is read, so the refusal is the
// answer here and the value is never built from a guess.
fn main() {
    let f = Into::into;
    println!("{}", 1);
}
