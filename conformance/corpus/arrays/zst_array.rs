// kind = "pass"
// stdout = "3 3 2\n"
// exit = 0
// ---
// An array of a zero-sized element: the array occupies no bytes, its length is the
// one its type carries, and a walk over it visits an element per index. The write
// through an index stores nothing and still leaves the array a length.
struct Marker;

fn main() {
    let values = [Marker, Marker, Marker];
    let mut visited = 0;
    for _marker in &values {
        visited += 1;
    }
    let mut written = [Marker, Marker];
    written[0] = Marker;
    println!("{} {} {}", values.len(), visited, written.len());
}
