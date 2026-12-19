// kind = "refuse"
// code = "BUSTY002"
// phrase = "`helper::name_of` is a generic function `helper` declares"
// stdout = "helper::My\n"
// exit = 0
//
// A public *function* that declares type parameters of its own is a name the
// dependency exports and this image cannot carry — the `fn` record has no field for
// generics. It used to be published as a function of no type parameters, and both
// positions of a call were then wrong in one direction: this spelling, which rustc
// accepts and runs, was refused `E0107` in the dependent, and a bare `name_of()` was
// *accepted* where rustc wants an annotation and died at the link on a template
// symbol no object holds.
//
// `withheld_method_refused` pins the same rule one record kind over; this row pins
// it for a free function, and pins the sentence rather than only the code, so a
// return of "no such function" fails here.
//
// The sentence names the *body* this build does not have rather than the name being
// unavailable: the name binds, so `use helper::name_of;` is a program rustc runs and
// compiles here, and what a dependent cannot take is a value from it.
// ---
fn main() {
    let name = helper::name_of::<helper::My>();
    println!("{}", name);
}
