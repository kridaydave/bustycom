// kind = "error"
// code = "E0423"
//
// A call whose only declaration is a trait: rustc names the other namespace
// rather than claiming the name is unknown, and does not describe the call as a
// surface this build has not implemented.
// ---
trait Marker {
    fn value(&self) -> u8;
}

fn main() {
    Marker();
}
