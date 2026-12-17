// A `vis` fragment may match nothing at all, so rustc restricts what may follow it
// in a matcher — a `,`, an ident or a type — and refuses the *definition* when
// anything else is written there: "`$v:vis` is followed by `=`, which is not
// allowed for `vis` fragments". Matching an empty visibility and then reading
// `= 1` as the rest of the matcher is what rustc never does, so this build must not
// do it either.
macro_rules! m { ($v:vis = 1) => { } }
fn main() { m!(pub); }
