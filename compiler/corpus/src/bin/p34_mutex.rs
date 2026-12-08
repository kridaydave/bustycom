// `std::sync::Mutex`: a heap cell a `lock` hands out a guard for. The guard is
// where the value is read and written, and it is dropped before the next `lock`,
// which is what a single-threaded program that never holds two guards does. There
// is no poisoning to meet: nothing here unwinds.
use std::sync::Mutex;

struct Counter {
    total: i64,
}

fn main() {
    let cell = Mutex::new(Counter { total: 0 });
    {
        let guard = cell.lock().unwrap();
        println!("{}", (*guard).total);
    }
    {
        let mut write = cell.lock().unwrap();
        *write = Counter { total: 40 };
    }
    let guard = cell.lock().unwrap();
    println!("{}", (*guard).total + 2);
}
