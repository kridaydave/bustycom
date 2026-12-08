// kind = "pass"
// stdout = "4 -2 6\n"
// exit = 0
//
// a fragment that is more than one token is substituted inside a group, as rustc
// substitutes it inside invisible delimiters: it keeps its own precedence, so an
// operator written beside the metavariable cannot reach into it. A one-token
// fragment is left exactly as written.
// ---
macro_rules! dbl { ($e:expr) => { $e * 2 }; }
macro_rules! neg { ($e:expr) => { 0 - $e }; }
macro_rules! plain { ($e:expr) => { $e * 2 }; }
fn main() {
    println!("{} {} {}", dbl!(1 + 1), neg!(1 + 1), plain!(3));
}
