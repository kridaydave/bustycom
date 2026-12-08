// A call whose tokens match no arm. rustc refuses it too, as "no rules expected
// \`2\`", which carries no code of its own; this build's code for a macro that
// could not expand is BUSTY004.
macro_rules! m { () => { 1 } }
fn main() { println!("{}", m!(2)); }
