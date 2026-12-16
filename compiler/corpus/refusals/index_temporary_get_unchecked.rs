// An index whose base is not a place: `get_unchecked` on the call's own temporary.
// rustc reads `slice::from_raw_parts(..).get_unchecked(1)` as indexing the value the
// call answered with, and this build refuses that shape rather than reading it —
// binding the slice first is the shape it carries. The wall was met while
// `slice::from_raw_parts` was being built (BUST-656), in the case that had always
// written the chain in one line; that case now binds the slice, and this row is the
// wall it stepped around.
fn main() {
    let bytes = [7u8, 8];
    let second = unsafe { std::slice::from_raw_parts(bytes.as_ptr(), 2).get_unchecked(1) };
    println!("{}", second);
}
