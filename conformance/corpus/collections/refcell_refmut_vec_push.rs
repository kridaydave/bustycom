// kind = "pass"
// stdout = "1 3\n"
// exit = 0
//
// `RefMut<Vec<T>>` reaches the vector's own `push` through `DerefMut`
// ---
use std::cell::RefCell;

fn main() {
    let cell: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    let mut v = cell.borrow_mut();
    v.push(3u8);
    println!("{} {}", v.len(), v[0]);
}
