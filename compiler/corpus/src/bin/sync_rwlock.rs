// `RwLock<T>`: one word for both sides, the top bit a writer's and the bits below it
// a reader count. Two readers hold at once and `try_write` reports them, a writer
// holds alone and `try_read` reports it, and both sides are free again once the
// guards' bindings end. The last two lines are the release: a count that is never
// given back leaves `try_write` failing forever, and a word that is never cleared
// leaves the final read spinning.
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
