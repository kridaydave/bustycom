// kind = "refuse"
// code = "BUSTY002"
// stdout = "{}\n"
// exit = 0
//
// `{{` is an escaped brace, so this prints two literal braces and takes no
// arguments. It is still format-string surface, and this build refuses any
// literal carrying a brace rather than printing one it has not parsed.
// ---
fn main() { println!("{{}}"); }
