// kind = "pass"
// stdout = "7 9 5\n"
// exit = 0
// ---
// `read_unaligned` and `write_unaligned` are the same load and store this build
// gives `read`/`write`: a value is read at the address it sits at, so the
// caller's promise that the address may be unaligned costs nothing to keep. The
// second pair is the one an alignment checker would reject — a `u64` field at
// offset 8 of a packed-looking struct is addressed as its own field here.
struct Packed {
    tag: u8,
    value: u64,
}

fn main() {
    let word: u32 = 7;
    let source: *const u32 = &word;
    let read = unsafe { source.read_unaligned() };
    let mut target: u32 = 0;
    let sink: *mut u32 = &mut target;
    unsafe { sink.write_unaligned(9u32) };
    let item = Packed { tag: 1, value: 5 };
    let field: *const u64 = &item.value;
    let peeked = unsafe { field.read_unaligned() };
    println!("{} {} {}", read, target, peeked);
}
