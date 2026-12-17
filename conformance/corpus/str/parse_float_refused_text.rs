// kind = "pass"
// stdout = "0 cannot parse float from empty string / ParseFloatError { kind: Empty }\n1 invalid float literal / ParseFloatError { kind: Invalid }\n2 invalid float literal / ParseFloatError { kind: Invalid }\n3 invalid float literal / ParseFloatError { kind: Invalid }\n4 invalid float literal / ParseFloatError { kind: Invalid }\n5 invalid float literal / ParseFloatError { kind: Invalid }\n6 invalid float literal / ParseFloatError { kind: Invalid }\n7 invalid float literal / ParseFloatError { kind: Invalid }\n8 invalid float literal / ParseFloatError { kind: Invalid }\n9 invalid float literal / ParseFloatError { kind: Invalid }\n10 invalid float literal / ParseFloatError { kind: Invalid }\n11 invalid float literal / ParseFloatError { kind: Invalid }\n"
// exit = 0
//
// The sentence a failed float `parse` prints is rustc's, byte for byte, and it
// is part of the answer: `""` is the empty-string sentence and every other
// refused text is `invalid float literal`, not the integer parser's
// "invalid digit found in string". Each line prints `Display` and then `Debug`,
// because a program that formats the error either way compares both.
//
// `inf`, `nan`, a sign, `.5` and `5.` are all *accepted* by rustc's grammar, so
// what is refused here is only what it refuses: a lone point, an exponent with no
// digits, a leading or trailing space, a digit separator, a hex prefix, and two
// signs in a row.
//
// Expected text was taken from rustc 1.99.0 parsing the same text.
// ---
fn main() {
    let bad = ["", ".", "1e", "1e+", " 1", "1 ", "1_0", "0x10", "in", "nanx", "1.2.3", "--1"];
    let mut i: usize = 0;
    while i < bad.len() {
        match bad[i].parse::<f64>() {
            Ok(v) => println!("{} ok {:x}", i, v.to_bits()),
            Err(e) => println!("{} {} / {:?}", i, e, e),
        }
        i += 1;
    }
}
