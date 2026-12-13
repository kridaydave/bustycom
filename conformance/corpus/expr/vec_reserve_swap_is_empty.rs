// kind = "pass"
// stdout = "5\n5\n5 0\n[30, 20, 10]\ntrue\nfalse\n"
// exit = 0
//
// Three `Vec` methods that were refused by name. `reserve(n)` asks for `n` past
// the length and takes it in one block — the same growth policy `push` uses, so a
// reservation that is already covered changes nothing and one that is not covers
// it. `swap` exchanges two bounds-checked elements. `is_empty` is the length
// against zero, before and after a push.
// ---
fn main() {
    let mut room: Vec<u32> = Vec::new();
    room.reserve(8);
    let mut i = 0;
    while i < 5 { room.push(i); i = i + 1; }
    println!("{}", room.len());
    room.reserve(1);
    println!("{}", room.len());
    room.reserve(100);
    println!("{} {}", room.len(), room[0]);

    let mut order: Vec<u32> = Vec::new();
    order.push(10);
    order.push(20);
    order.push(30);
    order.swap(0, 2);
    println!("{:?}", order);

    let mut empty: Vec<u32> = Vec::new();
    println!("{}", empty.is_empty());
    empty.push(1);
    println!("{}", empty.is_empty());
}
