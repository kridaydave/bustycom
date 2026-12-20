// kind = "error"
// code = "E0277"
// rustc_codes = ["E0277", "E0277"]
//
// The neighbour of `expr/from_char_rows.rs`: core gives `From<char>` to `u32`,
// `u64` and `u128` and to no other integer, so `u8::from(ch)` and `u16::from(ch)`
// are the trait bound either way — one per statement, which the header records in
// rustc's own order. This build read them as a missing associated function
// (`E0599 no function or associated item named `from` found for u8`) until the
// `char` source reached the conversion table; the sentence is now rustc's own.
// ---
fn main() {
    let c = 'a';
    let b = u8::from(c);
    println!("{}", b);
    let w = u16::from(c);
    println!("{}", w);
}
