// A repetition is transcribed once per iteration from one template, so a name its
// body binds would need to be fresh in each of them: refused rather than bound once
// and reused across the iterations, which reads the wrong value silently.
macro_rules! accumulate { ($($v:expr),*) => {{ let x = 0; $( let x = x + $v; )* x }} }
fn main() { println!("{}", accumulate!(1, 2, 3)); }
