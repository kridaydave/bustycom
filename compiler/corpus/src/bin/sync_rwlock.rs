// `RwLock<T>`: one word for both sides, the top bit a writer's and the bits below
// it a reader count. Two readers hold at once, a writer holds alone, and each
// side's `try_` call reports the other side's hold rather than taking one. The
// guards give the word back at the end of their scope, which is what the last two
// lines read: after both blocks the lock is free for either side again.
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
        let mut write = cell.write().unwrap();
        *write = 40;
        println!("{}", *write);
        println!("{}", cell.try_read().is_err());
    }
    println!("{}", *cell.read().unwrap());
    println!("{}", cell.try_write().is_ok());
}
