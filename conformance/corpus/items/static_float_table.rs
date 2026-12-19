// kind = "pass"
// stdout = "1111\n15\n1000\n"
// exit = 0
//
// A `static` whose initialiser is a table of float literals. rustc places the
// nine-hundred-odd bytes of a table like this in the object at the declaration;
// this build's const evaluator folded integers and not floats, so the initialiser
// was refused by name and `serde_json`'s `static POW10: [f64; 309]` — the powers
// of ten its float parser indexes — was one of that crate's walls.
//
// Both widths are here because they are two different byte patterns and two
// different spellings in the text path: an `f64` is written as a decimal and an
// `f32` as the hex form of the value, and the reader that turns the text back into
// an object has to agree with the writer about both.
// ---
static TABLE: [f64; 4] = [1e000, 1e001, 1e002, 1e003];
static SMALL: [f32; 3] = [0.5, 1.25, 2.0];
static ONE: f64 = 1.0e3;

fn main() {
    let mut i = 0usize;
    let mut sum = 0.0f64;
    while i < 4 {
        sum += TABLE[i];
        i += 1;
    }
    println!("{}", sum as i64);
    let mut j = 0usize;
    let mut total = 0.0f32;
    while j < 3 {
        total += SMALL[j];
        j += 1;
    }
    println!("{}", (total * 4.0) as i64);
    println!("{}", ONE as i64);
}
