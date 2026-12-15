// kind = "pass"
// stdout = "5 0\n"
// exit = 0
//
// `insert` over a zero-sized element: the length is the whole of what is inserted.
// There is no capacity to ask for, no run of element bytes to shift up, and no
// value to store — the value being inserted has no type of its own either, so an
// element-type check that compares the two spellings of nothing refuses a program
// rustc runs. The bounds are still the caller-visible rule: `len` itself appends.
// ---
struct Marker;

fn main() {
    let mut values: Vec<Marker> = Vec::new();
    values.push(Marker);
    values.push(Marker);
    values.insert(1, Marker);
    values.insert(0, Marker);
    values.insert(4, Marker);
    println!("{} {}", values.len(), core::mem::size_of::<Marker>());
}
