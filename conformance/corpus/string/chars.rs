// kind = "pass"
// stdout = "5 127886 11\n1798\ntrue 0\n\u00bd\u00e9 4\n"
// exit = 0
//
// `chars` and `bytes` as `for` heads: a scalar per Unicode character and a byte per byte, over text that is not ASCII (`é`, `€` and `𝄞` are two, three and four bytes).
// ---
fn main() {
    let text = "aé€𝄞z";
    let mut scalars = 0;
    let mut sum = 0u32;
    for c in text.chars() {
        scalars = scalars + 1;
        sum = sum + c as u32;
    }
    println!("{} {} {}", scalars, sum, text.len());
    let mut bytes = 0u64;
    for b in text.bytes() {
        bytes = bytes + b as u64;
    }
    println!("{}", bytes);
    let empty = "";
    println!("{} {}", empty.is_empty(), empty.len());
    let mut seen = String::new();
    for c in "½é".chars() {
        seen.push(c);
    }
    println!("{} {}", seen, seen.as_str().len());
}
