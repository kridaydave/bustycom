// kind = "pass"
// stdout = "97 true true\n90 true true\n57 false true\n95 false true\n32 false false\n127 false false\n233 true true\nfalse\n"
// exit = 0
// ---
// unicode-ident's ASCII fast path is a 128-bit bitmap test: `ASCII_START & (1 <<
// ch as u128) != 0`, a `char` cast to `u128` used as the shift amount against a
// constant with the top bits set. Every ASCII identifier character is one bit of
// one constant, so a shift computed at the wrong width, or a `char as u128` that
// does not widen, turns `A` into a non-identifier and `_` into a start character.
const ASCII_START: u128 = 0x7fffffe07fffffe0000000000000000;
const ASCII_CONTINUE: u128 = 0x7fffffe87fffffe03ff000000000000;

fn is_xid_start(ch: char) -> bool {
    if ch.is_ascii() {
        return ASCII_START & (1 << ch as u128) != 0;
    }
    ch == 'é'
}

fn is_xid_continue(ch: char) -> bool {
    if ch.is_ascii() {
        return ASCII_CONTINUE & (1 << ch as u128) != 0;
    }
    ch == 'é'
}

fn row(ch: char) {
    println!("{} {} {}", ch as u32, is_xid_start(ch), is_xid_continue(ch));
}

fn main() {
    row('a');
    row('Z');
    row('9');
    row('_');
    row(' ');
    row('\u{7f}');
    row('é');
    println!("{}", (1u128 << 127) & ASCII_START != 0);
}
