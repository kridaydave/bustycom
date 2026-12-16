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
