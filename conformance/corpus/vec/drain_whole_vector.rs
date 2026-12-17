// kind = "pass"
// stdout = "taken [1, 2, 3, 4, 5] 5\nafter [] 0 true\nreuse [9] true\nempty [9] 1 0\nnone 0 0\n[1, 2] []\nunits 2 0\n"
// exit = 0
//
// `v.drain(..)` hands back every element, in order, and leaves the vector empty
// with the buffer it already had: rustc's documented "the capacity of the vector
// is unchanged", so the `push` after it reuses the block rather than allocating.
// An empty vector drains to an empty answer, the by-name `Vec::drain(&mut v, ..)`
// is the same call written as a path, and an element of no bytes moves by its
// count alone.
// ---
fn take(v: &mut Vec<i64>) -> Vec<i64> {
    v.drain(..).collect()
}

fn main() {
    let mut v: Vec<i64> = (1..=5).collect();
    let cap = v.capacity();
    let taken = take(&mut v);
    println!("taken {:?} {}", taken, taken.len());
    println!("after {:?} {} {}", v, v.len(), v.capacity() == cap);
    v.push(9);
    println!("reuse {:?} {}", v, v.capacity() == cap);
    let empty: Vec<i64> = v.drain(..).collect();
    println!("empty {:?} {} {}", empty, empty.len(), v.len());
    let mut w: Vec<i64> = Vec::new();
    let nothing: Vec<i64> = w.drain(..).collect();
    println!("none {} {}", nothing.len(), w.len());
    let mut by_name: Vec<u8> = Vec::new();
    by_name.push(1);
    by_name.push(2);
    let named: Vec<u8> = Vec::drain(&mut by_name, ..).collect();
    println!("{:?} {:?}", named, by_name);
    let mut z: Vec<()> = Vec::new();
    z.push(());
    z.push(());
    let units: Vec<()> = z.drain(..).collect();
    println!("units {} {}", units.len(), z.len());
}
