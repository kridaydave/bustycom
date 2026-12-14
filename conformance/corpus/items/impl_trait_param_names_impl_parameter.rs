// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// An `impl` block's parameter is in scope in a method's bounds, not only in its
// parameter and return types: `impl<V: Copy> Finder<V>` may write `impl Fn(V) ->
// usize`, and `V` there is the block's parameter, not an unknown name. This is
// memchr's `search_chunk(&self, mask_to_offset: impl Fn(<<V as Vector>::Eq as
// CmpEq>::Mask) -> usize)` with the projection taken out.
// ---
struct Finder<V> {
    v: V,
}

impl<V: Copy> Finder<V> {
    fn chunk(&self, to_offset: impl Fn(V) -> usize) -> usize {
        to_offset(self.v)
    }
}

fn as_index(v: u8) -> usize {
    v as usize
}

fn main() {
    let finder = Finder { v: 4u8 };
    println!("{}", finder.chunk(as_index));
}
