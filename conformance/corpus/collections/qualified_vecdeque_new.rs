// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// TLDR: `std::collections::VecDeque::new()` — the ring's constructor by its full
// path — is the same empty ring the imported name builds.
//
// The deque's table already read `with_capacity` beside `new`; neither was reachable
// through a qualified path, because the qualifier it resolved was one segment long.
// ---
fn main() {
    let q: std::collections::VecDeque<u8> = std::collections::VecDeque::new();
    println!("{}", q.len());
}
