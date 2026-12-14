// kind = "pass"
// stdout = "255 128 127 0\n255 2\n"
// exit = 0
//
// `b'\xNN'` is a byte literal, so the same escape is one byte of that value: the
// literal path and the byte-string path share the decoder, and this pins the
// single-byte spelling of it — `b'\xff'` reads 255 rather than the 195 `C3` of
// `U+00FF`'s UTF-8. The edge pair `b'\x80'`/`b'\x7f'` and the NUL terminator ride
// with it, and the last row is a `b'\xff'` inside an array where the byte string
// would otherwise be the only shape that spelled one.
// ---
fn main() {
    let high = b'\xff';
    let edge = b'\x80';
    let top = b'\x7f';
    let zero = b'\x00';
    println!("{} {} {} {}", high, edge, top, zero);
    let bytes: &[u8] = &[b'\xff', b'\n'];
    println!("{} {}", bytes[0], bytes.len());
}
