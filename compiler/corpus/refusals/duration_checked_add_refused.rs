// `Duration::checked_add` refuses by the method's own name: the saturation point is
// rustc's to define and this build does not model it.

use std::time::Duration;

fn main() {
    let d = Duration::from_secs(1);
    println!("{}", d.checked_add(Duration::from_secs(1)).unwrap().as_secs());
}
