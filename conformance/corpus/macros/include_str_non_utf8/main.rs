// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "`include_str!` reads `bad.txt` at compile time and it is not valid UTF-8 (`hello` then `0xff 0xfe`), so both compilers refuse it; rustc's diagnostic carries no code, which is what `rustc_code = \"none\"` declares"
// ---
fn main() {
    let text = include_str!("bad.txt");
    println!("{}", text.len());
}
