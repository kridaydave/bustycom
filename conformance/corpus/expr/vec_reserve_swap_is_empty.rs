// kind = "pass"
// stdout = "8\n5\n5\n5 0\n4 7 8\n[30, 20, 10]\n2\ntrue\nfalse\n"
// exit = 0
//
// Three `Vec` methods that were refused by name. `reserve(n)` asks for `n` past
// the length and takes it in one block — the same growth policy `push` uses, so a
// reservation that is already covered changes nothing and one that is not covers
// it. `swap` exchanges two bounds-checked elements. `is_empty` is the length
// against zero, before and after a push.
//
// Two rows exist because the statements can be wrong in ways the obvious case
// cannot see: `wide` reserves a `Vec` of a 16-byte struct before any push (an
// element wider than the `usize` the count carries, which is how a reservation
// sized from the count corrupts the heap), and `pair` swaps after two pushes and
// reads only the length, so the module must link its own out-of-bounds panic
// without any other statement pulling one in.
// ---
struct Pair { a: i64, b: i64 }

fn main() {
    let mut room: Vec<u32> = Vec::new();
    room.reserve(8);
    println!("{}", room.capacity());
    let mut i = 0;
    while i < 5 { room.push(i); i = i + 1; }
    println!("{}", room.len());
    room.reserve(1);
    println!("{}", room.len());
    room.reserve(100);
    println!("{} {}", room.len(), room[0]);

    let mut wide: Vec<Pair> = Vec::new();
    wide.reserve(4);
    wide.push(Pair { a: 1, b: 2 });
    wide.push(Pair { a: 3, b: 4 });
    wide.push(Pair { a: 5, b: 6 });
    wide.push(Pair { a: 7, b: 8 });
    println!("{} {} {}", wide.len(), wide[3].a, wide[3].b);

    let mut order: Vec<u32> = Vec::new();
    order.push(10);
    order.push(20);
    order.push(30);
    order.swap(0, 2);
    println!("{:?}", order);

    let mut pair: Vec<u32> = Vec::new();
    pair.push(1);
    pair.push(2);
    pair.swap(1, 0);
    println!("{}", pair.len());

    let mut empty: Vec<u32> = Vec::new();
    println!("{}", empty.is_empty());
    empty.push(1);
    println!("{}", empty.is_empty());
}
