// kind = "pass"
// stdout = "0 0 0\n1 1 16\n2 2 32\n3 3 48\n4 4 64\n5 5 80\n6 6 96\n7 7 112\n8 8 128\n9 9 144\n10 10 160\n11 11 176\n12 12 192\n13 13 208\n14 14 224\n15 15 240\n16 10 160\n17 11 176\n18 12 192\n19 13 208\n20 14 224\n21 15 240\n22 -1 -1\n23 -1 -1\n24 -1 -1\n"
// exit = 0
//
// A `static` built by a `const fn` that loops and `match`es: `serde_json`'s
// `HEX0`/`HEX1` are exactly this shape — `build_hex_table(shift)` fills 256 entries
// with `match decode_hex_val_slow(ch as u8) { Some(val) => …, None => -1 }` — and
// the const evaluator folded `if` but not `match`, so the two statics were refused
// and the crate could not be built.
//
// The table is printed rather than summarised: a wrong `match` here is a wrong
// byte in a hex decoder, and the only instrument that sees it is the digits.
// ---
const fn decode_slow(val: u8) -> Option<u8> {
    match val {
        b'0'..=b'9' => Some(val - b'0'),
        b'A'..=b'F' => Some(val - b'A' + 10),
        b'a'..=b'f' => Some(val - b'a' + 10),
        _ => None,
    }
}

const fn build_table(shift: usize) -> [i16; 256] {
    let mut table = [0; 256];
    let mut ch = 0;
    while ch < 256 {
        table[ch] = match decode_slow(ch as u8) {
            Some(val) => (val as i16) << shift,
            None => -1,
        };
        ch += 1;
    }
    table
}

static HEX0: [i16; 256] = build_table(0);
static HEX1: [i16; 256] = build_table(4);

fn main() {
    let digits = b"0123456789ABCDEFabcdefghz";
    let mut at = 0usize;
    while at < digits.len() {
        let ch = digits[at] as usize;
        println!("{} {} {}", at, HEX0[ch], HEX1[ch]);
        at += 1;
    }
}
