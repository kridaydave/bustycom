// A call above its definition. A \`macro_rules!\` macro is textual scope, so
// rustc says "cannot find macro \`later\` in this scope" and this build says which
// definition the call is above.
fn main() { println!("{}", later!()); }
macro_rules! later { () => { 1 } }
