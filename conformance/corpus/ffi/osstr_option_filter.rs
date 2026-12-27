// kind = "pass"
// stdout = "true\ntrue\n"
// exit = 0
// ---
use std::ffi::OsStr;

fn main() {
    let text = OsStr::new("x");
    let some: Option<&OsStr> = Some(text);
    let kept = some.filter(|value| !value.is_empty());
    println!("{}", kept.is_some());
    let none: Option<&OsStr> = None;
    println!("{}", none.unwrap_or_default().is_empty());
}
