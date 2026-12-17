// kind = "pass"
// stdout = "false 2.5\n"
// exit = 0
// ---
// `s.parse::<f64>()` — csv-core's `is_non_numeric` classifier. This row arrived as a
// refusal: `str::parse` lowered to the integer routine (`Intrinsic::StrParseInt`) with
// no float arm, and the row pinned the gap by name. #1312 landed the correctly rounded
// decimal-to-binary conversion, so the row is promoted here in place — same path, `kind`
// flipped — and it now demands rustc's answer, which is the `f64` the text denotes.
fn main() {
    let s = "2.5";
    println!("{} {}", s.parse::<f64>().is_err(), s.parse::<f64>().unwrap_or(0.0));
}
