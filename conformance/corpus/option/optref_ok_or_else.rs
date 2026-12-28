// kind = "pass"
// stdout = "hi\nmissing\n"
// exit = 0
//
// `Option<&T>::ok_or_else` turns the niche option into `Result<&T, E>`
// ---
fn f(o: Option<&String>) -> Result<&String, String> {
    o.ok_or_else(|| String::from("missing"))
}
fn main() {
    let s = String::from("hi");
    if let Ok(x) = f(Some(&s)) {
        println!("{}", x);
    }
    if let Err(e) = f(None) {
        println!("{}", e);
    }
}
