// kind = "pass"
// stdout = "abc\n"
// exit = 0
//
// `str::to_lowercase` is a **Unicode** case mapping in rustc — a `CaseMap` table
// with multi-scalar expansions (`ß`→`ss`). This build reads the same table.
// ---
fn main() {
    let s = String::from("ABC");
    println!("{}", s.to_lowercase());
}
