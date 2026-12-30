// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// Comparing two `Vec<(A, B)>` whose tuple elements own storage, syn's
// `Punctuated<GenericArgument, Comma>` PartialEq shape: lengths first, then each
// pair of tuple positions through their own `PartialEq::eq` by reference.
// This build refused the comparison as BUSTY002 ("a comparison between vectors
// of `(GenericArgument, Comma)` ... element by element").
// ---
#[derive(PartialEq)] struct G(String);
#[derive(PartialEq)] struct C;
fn main(){ let a: Vec<(G,C)> = vec![(G(String::from("a")),C)]; let b: Vec<(G,C)> = vec![(G(String::from("a")),C)]; println!("{}", a==b); }
