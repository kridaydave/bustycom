// kind = "pass"
// stdout = "none 0\nsome 3\nerr 7\n"
// exit = 0
//
// The union of `Ok(Some(..))` and `Ok(None)` covers `Ok(_)` of a
// `Result<Option<u8>, u8>`. The exhaustiveness walk asked the payload question
// about the declaration's `T` rather than the type's `Option<u8>`, so this match
// was refused `E0004: Result::Ok not covered` — a refusal of a program rustc
// builds, and one the floor's own proc-macro surface writes.
// ---
fn describe(r: Result<Option<u8>, u8>) -> String {
    match r {
        Ok(Some(v)) => format!("some {}", v),
        Ok(None) => "none 0".to_owned(),
        Err(e) => format!("err {}", e),
    }
}

fn main() {
    println!("{}", describe(Ok(None)));
    println!("{}", describe(Ok(Some(3))));
    println!("{}", describe(Err(7)));
}
