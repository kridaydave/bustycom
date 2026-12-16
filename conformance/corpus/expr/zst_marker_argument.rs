// kind = "pass"
// stdout = "7 7\n"
// exit = 0
// ---
// A marker — a struct of no fields — passed by value. Both backends drop a parameter
// of no bytes from their signatures, so the argument moves nothing and the callee
// reads nothing: `Span` in proc-macro2 is this shape with `span_locations` off, and
// the call site refused it as a zero-sized parameter while the declared signature had
// already been accepted. The call in a struct field's own scope is the second
// spelling: a place read into an argument rather than a fresh value.
struct Marker;

fn take(marker: Marker) -> u32 {
    let Marker = marker;
    7
}

struct Holder {
    marker: Marker,
    weight: u32,
}

fn main() {
    let holder = Holder { marker: Marker, weight: take(Marker) };
    println!("{} {}", take(Marker), holder.weight);
}
