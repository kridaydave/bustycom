// kind = "pass"
// stdout = "7 0\n4 10 12 13\nfalse\n2 11\n"
// exit = 0
//
// A reference whose pointee is an array: `&[u8; 4]` and `&mut [u8; 4]`. An index,
// a range and a length are asked of the array behind the reference, and a write
// through `&mut` lands in the caller's array.
// ---
fn put(buf: &mut [u8; 4], at: usize, value: u8) {
    buf[at] = value;
}

fn read(buf: &[u8; 4]) -> u8 {
    buf[2]
}

fn fill(buf: &mut [u8; 4], from: u8) -> usize {
    let mut i = 0;
    while i < buf.len() {
        buf[i] = from + i as u8;
        i = i + 1;
    }
    buf.len()
}

fn main() {
    let mut a = [0u8; 4];
    put(&mut a, 1, 7);
    println!("{} {}", a[1], read(&a));
    let n = fill(&mut a, 10);
    println!("{} {} {} {}", n, a[0], a[2], a[3]);
    println!("{}", a.is_empty());
    let s = &a[1..3];
    println!("{} {}", s.len(), s[0]);
}
