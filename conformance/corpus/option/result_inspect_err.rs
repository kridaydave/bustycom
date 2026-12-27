// kind = "pass"
// stdout = "3 true\n"
// exit = 0
// ---
//
// `Result::inspect_err` runs the closure on the error payload by reference and
// hands the same result on. clap_builder uses it around `parse`.
fn main() {
    let r: Result<i32, String> = Err(String::from("bad"));
    let mut seen = 0;
    let out = r.inspect_err(|e| {
        seen = e.len();
    });
    println!("{} {}", seen, out.is_err());
}
