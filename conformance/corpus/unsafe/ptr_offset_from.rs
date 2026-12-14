// kind = "pass"
// stdout = "2 -2 6 119\n"
// exit = 0
// ---
// `offset_from` answers the element distance as an `isize`: two on from the
// first element is `2`, the first from there is `-2`, and over bytes the
// distance is the number of bytes, because the element is one byte wide.
fn main() {
    let values = [10u32, 20, 30, 40];
    let first: *const u32 = values.as_ptr();
    let third: *const u32 = unsafe { first.add(2) };
    let ahead = unsafe { third.offset_from(first) };
    let behind = unsafe { first.offset_from(third) };
    let text = b"hello world";
    let start: *const u8 = text.as_ptr();
    let found: *const u8 = unsafe { start.add(6) };
    let distance = unsafe { found.offset_from(start) };
    let byte = unsafe { *found };
    println!("{} {} {} {}", ahead, behind, distance, byte);
}
