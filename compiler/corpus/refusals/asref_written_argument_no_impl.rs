// A call whose written list no impl answers names the instantiation it asked
// for: `AsRef::<[u8]>::as_ref(&s)` on a type with no `AsRef` impl is
// `S: AsRef<[u8]>`, and the argument is part of the sentence. A bound that
// drops it (`S: AsRef`) sends a reader to look for a missing impl of a trait the
// program wrote at an argument, and names a set the call never asked about.

struct S(u8);

fn main() {
    let s = S(1);
    let bytes: &[u8] = AsRef::<[u8]>::as_ref(&s);
    println!("{}", bytes.len());
}
