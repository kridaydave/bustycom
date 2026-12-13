// kind = "pass"
// stdout = "4 7 42 42\n6 99\n"
// exit = 0
// ---
//
// Each fragment specifier proven through a `macro_rules!` written in one module
// and invoked from another under `#[macro_use]`: `$t:ty`, `$e:expr`, `$i:ident`,
// `$p:path`, `$t:tt` (a repetition), and `$l:literal`.
#[macro_use]
mod defs {
    macro_rules! m_ty    { ($t:ty)    => { core::mem::size_of::<$t>() }; }
    macro_rules! m_expr  { ($e:expr)  => { $e }; }
    macro_rules! m_ident { ($i:ident) => { $i }; }
    macro_rules! m_path  { ($p:path, $a:expr, $b:expr) => { $p($a, $b) }; }
    macro_rules! m_tt    { ($($t:tt)+) => { (0 $(+ $t)*) }; }
    macro_rules! m_lit   { ($l:literal) => { $l }; }
    pub fn add(a: i64, b: i64) -> i64 { a + b }
}
fn main() {
    let v = 42;
    println!("{} {} {} {}", m_ty!(u32), m_expr!(1 + 2 * 3), m_ident!(v), m_path!(defs::add, 20, 22));
    println!("{} {}", m_tt!(1 2 3), m_lit!(99));
}
