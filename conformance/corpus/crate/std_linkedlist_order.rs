// kind = "pass"
// stdout = "3\n10 20 30 end\n"
// exit = 0
//
// `LinkedList::push_back` appends, so the front-to-back order of the walk is the
// order the values were pushed: `10 20 30` and a length of 3. The order *is* the
// type's definition, which is why this case pins the bytes rather than the shape.
// ---
use std::collections::LinkedList;

fn main() {
    let mut list: LinkedList<i64> = LinkedList::new();
    list.push_back(10);
    list.push_back(20);
    list.push_back(30);
    println!("{}", list.len());
    for item in &list {
        print!("{item} ");
    }
    println!("end");
}
