// kind = "pass"
// stdout = "len 5 [1, 2, 9, 9, 9]\nsame 5\ncut 2 [1, 2]\nnested 3 1 2 2\ndrop 2\ndrop 3\ndrop 0\nleft 1\ndrop 1\n"
// exit = 0
//
// `resize(new_len, value)` is rustc's two halves in one call: the tail past the
// new length released, and the value cloned into the slots the length still has
// to reach. The rows below are the four things a resize must get right.
//
// Growing 2 to 5 fills exactly the three new slots with the value — `9, 9, 9` —
// and `resize` to the length already held changes nothing. Shrinking to 2 keeps
// `[1, 2]` and *runs the destructors* of the two it gives up: `drop 2` and
// `drop 3` are the tail releasing, in order, before the call returns.
//
// `Vec<Vec<u8>>` is the element whose value is a pointer: each of the three slots
// owns its own buffer (`1`, `2`, `2` bytes), so a resize that copied the three
// words would leave one allocation with three owners and the end of `main` would
// free it three times.
//
// The last block is the shrink path's value: `d.resize(1, D(0))` releases `D(2)`
// and `D(3)` and then drops the value it was handed, which rustc drops after the
// truncation rather than before it. `drop 0` after `drop 3` is that order.
// ---
#[derive(Clone)]
struct D(u32);
impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let mut v: Vec<u8> = Vec::new();
    v.push(1);
    v.push(2);
    v.resize(5, 9);
    println!("len {} {:?}", v.len(), v);
    v.resize(5, 7);
    println!("same {}", v.len());
    v.resize(2, 7);
    println!("cut {} {:?}", v.len(), v);
    let mut inner: Vec<u8> = Vec::new();
    inner.push(3);
    let mut w: Vec<Vec<u8>> = Vec::new();
    w.push(inner);
    let mut blank: Vec<u8> = Vec::new();
    blank.push(4);
    blank.push(5);
    w.resize(3, blank);
    println!("nested {} {} {} {}", w.len(), w[0].len(), w[1].len(), w[2].len());
    let mut d: Vec<D> = Vec::new();
    d.push(D(1));
    d.push(D(2));
    d.push(D(3));
    d.resize(1, D(0));
    println!("left {}", d.len());
}
