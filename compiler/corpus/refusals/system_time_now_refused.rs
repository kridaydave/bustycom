// `SystemTime::now` refuses by the method's own name: this build takes no clock
// reading, so there is no moment to answer with.

use std::time::SystemTime;
fn main(){ let t = SystemTime::now(); println!("{}", t.checked_add(std::time::Duration::from_secs(1)).is_some()); }
