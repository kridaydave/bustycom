// kind = "pass"
// stdout = "abcd 4 true\n1 7\n"
// exit = 0
//
// `String::reserve`: room for `n` more **bytes** in the string's buffer. The buffer is
// the three words a `Vec<u8>` has, so this is the vector's own reservation applied to
// the string's header — and the element is one byte by the string's definition, never
// the count's width. The capacity assertion is what makes the case a test of the
// reservation rather than of `push_str`: `abcd 4` prints whether `reserve(100)`
// allocated anything at all, and only the capacity can see that — rustc answers true
// for it on this program, which is what makes the row comparable. It does not bound
// the ask from above: a reservation eight times the ask still reads true here, and
// no portable assertion separates that from rustc's own growth policy. The text after
// both reservations is printed because a reservation that lost the buffer's contents
// or its length prints a shorter string rather than a wrong capacity. The second line
// is the same call on a `Vec<u8>`: the two must stay one mechanism.
// ---
fn main() {
    let mut acc = String::new();
    acc.reserve(32);
    acc.push_str("abc");
    acc.reserve(100);
    acc.push('d');
    println!("{} {} {}", acc, acc.len(), acc.capacity() >= 100);
    let mut v: Vec<u8> = Vec::new();
    v.reserve(2);
    v.push(7);
    println!("{} {}", v.len(), v[0]);
}
