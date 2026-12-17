// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
// phrase = "a generic method used as a value (`W::get`)"
//
// `W::get` where `W` is `struct W<T>` and `get` is a method of its impl: one
// address stands for one instantiation, and the written name names none, so this
// build refuses by name rather than emitting one instantiation's address for
// every `T`. rustc settles `T` from the use (`f(&W { v: 3u8 })`) and compiles
// the program, which is the behaviour recorded above.
// ---
struct W<T> {
    v: T,
}

impl<T: Copy> W<T> {
    fn get(&self) -> T {
        self.v
    }
}

fn main() {
    let f = W::get;
    println!("{}", f(&W { v: 3u8 }));
}
