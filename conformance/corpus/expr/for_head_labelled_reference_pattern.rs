// kind = "pass"
// stdout = "100\n"
// exit = 0
//
// A labelled `for` whose head is a pattern: `'outer: for &b in needle` names the
// loop and destructures the item in the same head. The label belongs to the loop
// and the head belongs to the binder, and they are independent — a `break 'outer`
// out of a head that binds through a reference leaves the same loop it names, and
// the loop after it walks the whole slice, which is the three bytes plus the one
// per turn.
//
// This is the seam between two changes that met: labelled loops, and `for &b in
// needle` being a pattern rather than a name.
// ---
fn main() {
    let needle: &[u8] = b"abc";
    let mut total = 0u32;
    'outer: for &b in needle {
        if b == b'b' {
            break 'outer;
        }
        total += b as u32;
    }
    for &b in needle {
        total += 1;
    }
    println!("{}", total);
}
