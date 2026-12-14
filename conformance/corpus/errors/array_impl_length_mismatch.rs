// kind = "error"
// code = "E0599"
//
// The length is part of the impl's key: `impl<T: Show> Show for [T; 3]` answers
// a three-element array and nothing else, so a four-element receiver has no
// `show` — rustc's E0599, not a call the template's element silently matches.
// Registered without the length (or matched on the element alone) this program
// would compile and read past the array's end.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Val(i64);

impl Show for Val {
    fn show(&self) -> i64 {
        self.0
    }
}

impl<T: Show> Show for [T; 3] {
    fn show(&self) -> i64 {
        self[0].show() + self[1].show() + self[2].show()
    }
}

fn main() {
    let four = [Val(1), Val(2), Val(4), Val(8)];
    println!("{}", four.show());
}
