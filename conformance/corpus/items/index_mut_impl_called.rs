// kind = "pass"
// stdout = "1 7\n"
// exit = 0
// notes = "`impl IndexMut<usize>` resolves beside the `Index` it needs, and its `&mut` answer writes the field the program reads back."
// ---
//
// `core::ops::IndexMut` is the trait a container implements to hand out a mutable
// slot, and `syn` implements it for `Punctuated`. The write goes through the call
// rather than through `pair[1] = 7`, which is the indexing-assignment lowering and
// a different mechanism: nothing here claims that one.
use core::ops::IndexMut;

struct Pair(u8, u8);

impl core::ops::Index<usize> for Pair {
    type Output = u8;

    fn index(&self, at: usize) -> &u8 {
        if at == 0 {
            &self.0
        } else {
            &self.1
        }
    }
}

impl IndexMut<usize> for Pair {
    fn index_mut(&mut self, at: usize) -> &mut u8 {
        if at == 0 {
            &mut self.0
        } else {
            &mut self.1
        }
    }
}

fn main() {
    let mut pair = Pair(1, 2);
    *pair.index_mut(1) = 7;
    println!("{} {}", pair.0, pair.1);
}
