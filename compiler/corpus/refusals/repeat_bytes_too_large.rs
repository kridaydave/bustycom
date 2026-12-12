// A repeat whose bytes, not whose count, is what the compiler cannot frame: 520-byte
// `Copy` elements times 1048576 is 545 MB of array, which the native backend would
// reserve four times over in one `i32` frame. This is a PIN, not a new refusal — the
// element-count bound refused this shape on master and the byte bound refuses it now
// — and it is here so that a repeat allowance that only counts elements fails a case.
#[derive(Clone, Copy)]
struct E {
    a: [u8; 520],
}

fn main() {
    let e = E { a: [0u8; 520] };
    let v = [e; 1048576];
    let first = v[0];
    println!("{}", first.a[0]);
}
