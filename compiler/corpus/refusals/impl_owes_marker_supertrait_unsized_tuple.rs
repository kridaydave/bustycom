// The sizedness walk reaches a bare slice nested in a tuple, so the refusal is
// not a special case for a slice written at the head: `([u8], u8)` has no size
// either, and rustc's E0277 names the whole written type. A build that answered
// the head alone would still accept this, the shape a table of type names would
// also miss.
trait Num: Copy {}

impl Num for ([u8], u8) {}

fn main() {}
