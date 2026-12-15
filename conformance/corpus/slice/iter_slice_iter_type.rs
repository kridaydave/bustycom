// kind = "pass"
// stdout = "5\nh\ni\nNone\n1 1 9\n24\n"
// exit = 0
// ---
// `core::slice::Iter`: the borrowed walk of a slice, as a value a signature can name
// and a loop can step. `proc-macro2`'s `RcVec::iter` answers it
// (`src/rcvec.rs:33`) and syn's `Punctuated` holds one, so the type has to exist
// and `.iter()` in a position that names it has to build it rather than a copy of
// the sequence. The item is `&T`: a slice's iterator copies nothing.
fn upper(s: &[char]) -> core::slice::Iter<char> {
    s.iter()
}

fn total(xs: &[u8]) -> u32 {
    let mut it: core::slice::Iter<u8> = xs.iter();
    let mut sum = 0u32;
    loop {
        match it.next() {
            Some(x) => sum = sum + (*x as u32),
            None => break,
        }
    }
    sum
}

fn main() {
    let a = [1u8, 2, 3, 4];
    let tail = &a[1..3];
    println!("{}", total(tail));
    let mut it = upper(&['h', 'i']);
    loop {
        match it.next() {
            Some(c) => println!("{}", c),
            None => break,
        }
    }
    let v: Vec<u8> = Vec::new();
    let mut empty = v.iter();
    println!("{:?}", empty.next());
    let b = [7u8, 8, 9];
    let mut stepped: core::slice::Iter<u8> = b.iter();
    if stepped.next().is_some() {}
    if stepped.next().is_some() {}
    println!("{} {} {}", stepped.len(), stepped.as_slice().len(), stepped.as_slice()[0]);
    let mut walked: core::slice::Iter<u8> = b.iter();
    let mut sum = 0u32;
    for x in walked {
        sum = sum + (*x as u32);
    }
    println!("{}", sum);
}
