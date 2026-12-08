// The \`item\` fragment specifier is one this build does not implement, and a
// matcher it cannot read is refused by name rather than matched as something else.
macro_rules! keep { ($item:item) => { $item } }
keep!(fn helper() -> i64 { 3 });
fn main() { println!("{}", helper()); }
