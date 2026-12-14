// kind = "pass"
// stdout = "abcd 4\n1 7\n"
// exit = 0
//
// `String::reserve`: room for `n` more bytes in the string's buffer. The buffer is the
// three words a `Vec<u8>` has, so this is the vector's own reservation applied to the
// string's header — and the element is one byte by the string's definition, never the
// count's width (a reservation sized as if the element were a `usize` allocates a
// quarter of what four pushes need and corrupts the heap on the fourth). The second
// line is the same call on a `Vec<u8>` from the same source: the two must stay one
// mechanism, so a change that special-cased strings by breaking the vector shows here.
// The text after both reservations is printed, because a reservation that lost the
// buffer's contents or its length prints a shorter string rather than a wrong capacity.
// ---
fn main() {
    let mut acc = String::new();
    acc.reserve(32);
    acc.push_str("abc");
    acc.reserve(64);
    acc.push('d');
    println!("{} {}", acc, acc.len());
    let mut v: Vec<u8> = Vec::new();
    v.reserve(2);
    v.push(7);
    println!("{} {}", v.len(), v[0]);
}
