// kind = "refuse"
// code = "BUSTY002"
// stdout = "hi from the forwarded body\n"
// exit = 0
//
// A PIN, NOT A PROOF. rustc prints the line: a `fn` forwarded through an `:item`
// fragment keeps its body and runs. bustc refuses it, because `strip_fn_bodies`
// blanks every function body before a macro sees its arguments, so a forwarded
// `fn` arrives with an empty body and the expansion would silently drop the real
// one (a `()`-returning body compiles to nothing, exit 0, no output).
//
// Master refused this shape too -- the `item` fragment was then unimplemented --
// so both sides refuse and this case pins the refusal rather than proving a newly
// compiled program. When body-preserving stripping lands, flip it to a pass case
// with this same stdout and exit: it becomes a proof (master refuses, the branch
// prints the line).
// ---
macro_rules! keep { ($i:item) => { $i } }
keep!(fn hi() { println!("hi from the forwarded body"); });
fn main() {
    hi();
}
