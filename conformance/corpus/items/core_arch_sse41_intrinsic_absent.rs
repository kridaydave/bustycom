// kind = "refuse"
// stdout = "absent at the import\n"
// exit = 0
// code = "BUSTY002"
//
// An sse4.1-only integer op: `_mm_shuffle_epi8` is outside the sse2 subset this
// build lowers, and it is refused at the import by name. A crate reaches this
// wall only when its own code calls an sse4.1 op — `zmij` gates that path on
// the sse4.1 target feature, which this build does not advertise, so the crate
// takes its sse2 branch and never asks for this name.
// ---
use core::arch::x86_64::_mm_shuffle_epi8;

fn main() {
    println!("absent at the import");
}
