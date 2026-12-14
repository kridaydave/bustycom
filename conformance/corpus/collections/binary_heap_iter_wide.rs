// kind = "pass"
// stdout = "wide: 340282366920938463463374607431768211455 1 18446744073709551616\nnarrow: 40000 7\n"
// exit = 0
//
// The iteration reads a slot at the *element's* width: `busty_heap_at` multiplies
// the index by the block's `esize`, which the constructor wrote from the element
// type, and never by the eight bytes of the index it is handed. A `u128` element
// is sixteen bytes, so an index strided by a `usize` prints half of each element
// — and the two halves of this case bracket the width: the `u16` arm is narrower
// than the index and still reads whole.
//
// Skip the other statements on purpose: this row is only a `push` loop's storage
// read, with no `pop` and no `clear`, so a defect here cannot be covered by a
// neighbour that sifts.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut wide: BinaryHeap<u128> = BinaryHeap::new();
    wide.push(1u128);
    wide.push(340282366920938463463374607431768211455u128);
    wide.push(18446744073709551616u128);
    print!("wide:");
    for v in &wide {
        print!(" {v}");
    }
    println!("");
    let mut narrow: BinaryHeap<u16> = BinaryHeap::new();
    narrow.push(40000u16);
    narrow.push(7u16);
    print!("narrow:");
    for v in &narrow {
        print!(" {v}");
    }
    println!("");
}
