// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// a repetition with no separator before another token: each element ends
// where the next begins, and the follow-set filter has to try every boundary
// to find the three
// ---
macro_rules! sum {
    ($($e:expr)*) => { 0 $(+ $e)* };
}
fn main() {
    println!("{}", sum!(1 2 3));
}
