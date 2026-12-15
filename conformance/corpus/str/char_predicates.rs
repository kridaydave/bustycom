// kind = "pass"
// stdout = "7 1 2 3 1 1 2 3 3 2 6 5\n"
// exit = 0
// ---
// `char`'s character classes, over scalars chosen to separate the classes that
// look alike: `U+0085`, `U+00A0` and `U+3000` are `White_Space` and not ASCII;
// `U+200B` is neither; `U+000B` is not `is_ascii_whitespace` though it is
// `is_whitespace`; `U+009F` is a C1 control and `U+007F` a C0 one. Every range is
// rustc's own, so the counts are rustc's — including `is_whitespace` over the
// sixteen `White_Space` ranges, which is the whole of that property.
fn b(x: bool) -> u32 { if x { 1 } else { 0 } }

fn main() {

    let scalars = ['a', 'Z', '7', ' ', '\u{85}', '\u{a0}', '\u{3000}', '\u{2008}', '\u{200b}', '\u{e9}', '\u{4e2d}', '\t', '\u{0b}', '\u{7f}', '\u{9f}', '!', '_', '~'];
    let mut ws = 0u32; let mut dig = 0u32; let mut alpha = 0u32; let mut aln = 0u32;
    let mut low = 0u32; let mut upp = 0u32; let mut wsa = 0u32; let mut ctla = 0u32;
    let mut punc = 0u32; let mut hex = 0u32; let mut graph = 0u32; let mut ctl = 0u32;
    let mut i = 0usize;
    while i < scalars.len() {
        let c = scalars[i];
        ws += b(c.is_whitespace());
        dig += b(c.is_ascii_digit());
        alpha += b(c.is_ascii_alphabetic());
        aln += b(c.is_ascii_alphanumeric());
        low += b(c.is_ascii_lowercase());
        upp += b(c.is_ascii_uppercase());
        wsa += b(c.is_ascii_whitespace());
        ctla += b(c.is_ascii_control());
        punc += b(c.is_ascii_punctuation());
        hex += b(c.is_ascii_hexdigit());
        graph += b(c.is_ascii_graphic());
        ctl += b(c.is_control());
        i += 1;
    }
    println!("{} {} {} {} {} {} {} {} {} {} {} {}", ws, dig, alpha, aln, low, upp, wsa, ctla, punc, hex, graph, ctl);
}
