// `static L: Mutex<i64> = Mutex::new(0)`: a lock at rest is the only reason the type
// exists — two functions sharing one — and a `static` whose initialiser is a call is
// "constant expression required", because a `static` here is materialised per body
// from its initialiser rather than given one address. rustc accepts it (`Mutex::new`
// is a `const fn` there) and this build refuses the initialiser, which is the wall in
// front of every lock a crate keeps at rest rather than in a local. It is a storage
// unit, not a `sync` one: the exclusion this build took is a word inside a handler a
// program holds, and a word it cannot write at rest is the next question.
use std::sync::Mutex;

static L: Mutex<i64> = Mutex::new(0);

fn main() {
    println!("{}", *L.lock().unwrap());
}
