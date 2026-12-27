// kind = "pass"
// stdout = "true\ntrue\n"
// exit = 0
// ---
use std::ffi::OsStr;

fn filtered() -> bool {
    let text = OsStr::new("x");
    let some: Option<&OsStr> = Some(text);
    some.filter(|value| !value.is_empty()).is_some()
}

fn default_empty() -> bool {
    let none: Option<&OsStr> = None;
    none.unwrap_or_default().is_empty()
}

fn main() {
    println!("{}", filtered());
    println!("{}", default_empty());
}
