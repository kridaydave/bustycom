// kind = "pass"
// stdout = "97\n233\n122\nA\nq\nb\n0\n127\n\\x01\n\\x0a\n"
// exit = 0
//
// The `From<char>` rows of core's primitive table, and the one `From` into `char`.
// core gives `From<char>` to exactly three integers — `u32`, `u64` and `u128`,
// each the zero-extending cast — and `From<u8>` to `char`. `u8::from(ch)` and
// `u16::from(ch)` are rustc's E0277, and `errors/from_char_without_an_impl.rs`
// pins that refusal so a later arm keyed on "a `char` source" cannot leak the
// family onto a width core does not give it.
//
// `csv 1.4.0` writes `u32::from(ch)` to format a control character
// (`src/debug.rs:32`), which the integer `from` table refused as a missing name
// rather than reading the row. `char::from(byte)` was already built; the
// reflexive `char::from(ch)` was refused as `char: From<char>` and is now the
// identity it is in rustc.
// ---
use std::fmt;

struct Esc(char);

impl fmt::Display for Esc {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "\\x{:02x}", u32::from(self.0))
    }
}

fn main() {
    println!("{}", u32::from('a'));
    println!("{}", u64::from('é'));
    println!("{}", u128::from('z'));
    println!("{}", char::from(65u8));
    println!("{}", char::from('q'));
    let bytes: &[u8] = b"abc";
    println!("{}", char::from(bytes[1]));
    println!("{}", char::from(0) as u32);
    println!("{}", u32::from('\u{7f}'));
    println!("{}", Esc('\u{1}'));
    println!("{}", Esc('\n'));
}
