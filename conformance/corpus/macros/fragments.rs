// kind = "pass"
// stdout = "2 3 5 1\n"
// exit = 0
//
// a fragment of more than one token: an expression keeps its precedence inside a
// group of its own, a path is spliced as written so it can still be called, a type
// is spliced as written so a reference stays a reference, and a pattern is spliced
// as written so a struct pattern stays a pattern
// ---
struct P { n: i64 }
mod m { pub fn f(x: i64) -> i64 { x + 1 } }
macro_rules! call { ($p:path, $v:expr) => { $p($v) }; }
struct Wrap<T> { v: T }
macro_rules! takes { ($t:ty, $v:expr) => { { let x: $t = $v; x.v } }; }
macro_rules! matches_it { ($p:pat) => { { match 7 { $p => 1, _ => 0 } } }; }
macro_rules! guard { ($v:expr) => {{ let n = 1; if m::f(0) == 0 + $v { n } else { 0 } }}; }
fn main() {
    let p = P { n: 5 };
    println!("{} {} {} {}", call!(m::f, 1), takes!(Wrap<i64>, Wrap { v: 3 }), p.n, matches_it!(matched) + guard!(1) - 1);
}
