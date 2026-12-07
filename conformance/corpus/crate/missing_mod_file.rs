// kind = "error"
// code = "E0583"
//
// `mod missing;` with no `missing.rs` and no `missing/mod.rs`: `E0583`.
// ---
mod missing;

fn main() {
    println!("x");
}
