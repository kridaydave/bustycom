// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// `SystemTime::now`, which this build refused by name rather than invent a moment.
// It is the machine's wall clock now — `clock_gettime(CLOCK_REALTIME)` through the
// C runtime's leaf, the same call rustc makes — so the reading is a real one and a
// moment plus a second is still `Some`. The printed value is a property (`is_some`)
// and never the reading itself, because a time is different on every run and the
// two compilers are compared byte for byte.
// ---
use std::time::SystemTime;
fn main(){ let t = SystemTime::now(); println!("{}", t.checked_add(std::time::Duration::from_secs(1)).is_some()); }
