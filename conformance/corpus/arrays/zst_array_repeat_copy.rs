// kind = "pass"
// stdout = "4 3 3\n"
// exit = 0
// ---
// The control for the repeat bound: a zero-sized element that derives `Clone` and
// `Copy` repeats, and each element reads back what the literal wrote. Without this
// row a fix that refused every zero-sized repeat would look the same as one that
// asks the bound.
#[derive(Clone, Copy)]
struct Z {
    v: u8,
}

fn main() {
    let values = [Z { v: 3 }; 4];
    println!("{} {} {}", values.len(), values[0].v, values[3].v);
}
