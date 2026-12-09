// A reference whose pointee is an array: `&[u8; N]` and `&mut [u8; N]`. An index,
// a range and a length are asked of the array behind the reference rather than of
// the reference, a write through `&mut` lands in the caller's array, and a
// reference to an array handed on keeps its type.

fn put(buf: &mut [u8; 4], at: usize, value: u8) {
    buf[at] = value;
}

fn read(buf: &[u8; 4]) -> u8 {
    buf[2]
}

// A write through the reference inside a loop, bounded by the array's own length,
// and the length handed back.
fn fill(buf: &mut [u8; 4], from: u8) -> usize {
    let mut i = 0;
    while i < buf.len() {
        buf[i] = from + i as u8;
        i = i + 1;
    }
    buf.len()
}

fn count(buf: &[u8; 4]) -> usize {
    buf.iter().count()
}

// The reference passed on unchanged: the callee's `&mut [u8; 4]` is the caller's.
fn put_twice(buf: &mut [u8; 4]) {
    put(buf, 0, 5);
    put(buf, 3, 6);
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
    println!("{}", count(&a));
    put_twice(&mut a);
    println!("{} {}", a[0], a[3]);
}
