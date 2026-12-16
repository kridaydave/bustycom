// kind = "pass"
// stdout = "L2\n0 0 7\nL9\n"
// exit = 0
//
// The accept direction of the orphan rule: a foreign trait on a local struct, a
// local trait on a shipped container, a local trait on a shipped container of a
// local type, a generic impl for a local struct, and a foreign trait whose local
// argument follows a covered parameter (`Vec<T>` covers `T`, so `Add<Local> for
// Vec<T>` is legal). Each of these must keep compiling.
// ---
struct Local {
    n: i64,
}

struct Wrap<T> {
    inner: T,
}

trait LocalTrait {
    fn go(&self) -> i64;
}

impl std::fmt::Display for Local {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "L{}", self.n)
    }
}

impl LocalTrait for Vec<u8> {
    fn go(&self) -> i64 {
        self.len() as i64
    }
}

impl LocalTrait for Vec<Local> {
    fn go(&self) -> i64 {
        self.len() as i64 * 10
    }
}

impl<T> LocalTrait for Wrap<T> {
    fn go(&self) -> i64 {
        self.inner_constant()
    }
}

impl<T> std::ops::Add<Local> for Vec<T> {
    type Output = Local;
    fn add(self, rhs: Local) -> Local {
        rhs
    }
}

impl<T> Wrap<T> {
    fn inner_constant(&self) -> i64 {
        7
    }
}

fn main() {
    println!("{}", Local { n: 2 });
    let a: Vec<u8> = Vec::new();
    let b: Vec<Local> = Vec::new();
    println!("{} {} {}", a.go(), b.go(), Wrap { inner: 1 }.go());
    let c: Vec<u8> = Vec::new();
    let l = c + Local { n: 9 };
    println!("{}", l);
}
