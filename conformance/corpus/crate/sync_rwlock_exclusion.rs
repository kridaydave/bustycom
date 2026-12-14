// kind = "pass"
// stdout = "7 7\ntrue\n7\ntrue\ntrue\ntrue\n"
// exit = 0
//
// The two sides of an `RwLock` share one word, so both facts can be observed
// without a thread: two readers hold at once (and a `try_write` between them
// reports the hold rather than taking the word), and a writer excludes readers the
// same way. A lock that recorded nothing would print `false` on every `is_err`,
// and one with a single side would refuse the second reader.
// ---
use std::sync::RwLock;

fn main() {
    let cell = RwLock::new(7i64);
    {
        let first = cell.read().unwrap();
        let second = cell.read().unwrap();
        println!("{} {}", *first, *second);
        println!("{}", cell.try_write().is_err());
    }
    {
        let write = cell.write().unwrap();
        println!("{}", *write);
        println!("{}", cell.try_read().is_err());
        println!("{}", cell.try_write().is_err());
    }
    println!("{}", cell.try_read().is_ok());
}
