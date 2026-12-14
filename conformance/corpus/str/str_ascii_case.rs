// kind = "pass"
// stdout = "\u00c9cole \u00c4rger \u039f\u0394\u039f\u03a3 \u041f\u0420\u0418\u0412\u0415\u0422 \u65e5\u672c\u8a9e abc\n\u00c9COLE \u00c4RGER \u039f\u0394\u039f\u03a3 \u041f\u0420\u0418\u0412\u0415\u0422 \u65e5\u672c\u8a9e ABC\nlen=49\n[]\n[@az[`az{]\n[@AZ[`AZ{]\nmixed\nMIXED\nl\u00d6wer\nkept=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n"
// exit = 0
//
// `str::to_ascii_lowercase` / `to_ascii_uppercase`: the same bytes with the ASCII
// alphabet folded, in a `String` of its own. Every byte at or above 0x80 is copied
// unchanged — rustc's mapping is ASCII's, so a Greek, Cyrillic or Latin-1 scalar is
// neither decoded nor rewritten. The printed length pins that: it is the source's
// byte count, which a build that decoded and case-mapped by Unicode would not
// necessarily answer.
//
// The owned answer is read **after** the source's scope has ended and the source's
// buffer has been handed back to the allocator for another `String` to take, so an
// answer that were a view of its receiver would print the reused buffer — and the
// `String` receiver is exercised both as a place and as a temporary, the two view
// paths the checker builds.
// ---
fn main() {
    let mixed = "ÉCOLE Ärger ΟΔΟΣ ПРИВЕТ 日本語 abc";
    println!("{}", mixed.to_ascii_lowercase());
    println!("{}", mixed.to_ascii_uppercase());
    println!("len={}", mixed.to_ascii_lowercase().len());

    // The empty text, and the four boundaries of the two alphabets: `@` and `[`
    // sit either side of `A`-`Z`, the backtick and `{` either side of `a`-`z`.
    println!("[{}]", "".to_ascii_lowercase());
    println!("[{}]", "@AZ[`az{".to_ascii_lowercase());
    println!("[{}]", "@AZ[`az{".to_ascii_uppercase());

    let owned = String::from("MiXeD");
    println!("{}", owned.to_ascii_lowercase());
    println!("{}", String::from("MiXeD").to_ascii_uppercase());
    println!("{}", String::from("LÖWER").to_ascii_lowercase());

    let kept: String = {
        let source = String::from("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        source.to_ascii_lowercase()
    };
    let mut i = 0;
    while i < 30 {
        let stolen = String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let _ = stolen.len();
        i += 1;
    }
    println!("kept={}", kept);
}
