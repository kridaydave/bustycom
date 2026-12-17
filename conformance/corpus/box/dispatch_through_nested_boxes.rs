// kind = "pass"
// stdout = "one 1\ntwo 2\nthree 3\nbump 5 then 5\nfield 5\nempty 700\nempty deep 700\ntemporary 8\nrelease 8\ndone\nrelease 5\nrelease 5\nrelease 3\nrelease 2\nrelease 1\n"
// exit = 0
//
// A method called on an object held behind more than one `Box`. `Box<dyn Trait>`
// is the object's own two words here — a data word and a table — so one layer
// dispatched through it; `Box<Box<dyn Trait>>` is a *word pointing at* that pair,
// and every deeper layer was read as if the pair sat in the word itself. The call
// loaded its table out of the receiver's single word, which is the block's
// address and not a table, and died in the first method it reached — a null-table
// call on a program rustc runs.
//
// The three stacks are one, two and three boxes over the same payload, and the
// doubly boxed `Empty` payload is the zero-sized case `#1183` guarantees: its
// allocation is `Dangling`'s alignment word, not a block. `bump` is written as a
// receiver of `&mut self` so the dispatch also proves the place the object is
// borrowed from is the outer box's pointee — and `Holder`'s field, the temporary
// `make(8)` and the `drop` order all reach the same read by different routes.
// `Meter` prints from `Drop`, so a release that runs twice or never shows in the
// bytes: rustc's order is the block's, then the bindings in reverse.
// ---
trait Probe {
    fn read(&self) -> i64;
    fn bump(&mut self) -> i64;
}

struct Meter {
    at: i64,
}

struct Empty;

impl Drop for Meter {
    fn drop(&mut self) {
        println!("release {}", self.at);
    }
}

impl Probe for Meter {
    fn read(&self) -> i64 {
        self.at
    }
    fn bump(&mut self) -> i64 {
        self.at += 1;
        self.at
    }
}

impl Probe for Empty {
    fn read(&self) -> i64 {
        700
    }
    fn bump(&mut self) -> i64 {
        701
    }
}

struct Holder {
    boxed: Box<Box<dyn Probe>>,
}

fn make(at: i64) -> Box<Box<dyn Probe>> {
    Box::new(Box::new(Meter { at }))
}

fn main() {
    let one: Box<dyn Probe> = Box::new(Meter { at: 1 });
    println!("one {}", one.read());

    let two: Box<Box<dyn Probe>> = Box::new(Box::new(Meter { at: 2 }));
    println!("two {}", two.read());

    let three: Box<Box<Box<dyn Probe>>> = Box::new(Box::new(Box::new(Meter { at: 3 })));
    println!("three {}", three.read());

    let mut bumped: Box<Box<dyn Probe>> = Box::new(Box::new(Meter { at: 4 }));
    println!("bump {} then {}", bumped.bump(), bumped.read());

    let holder = Holder { boxed: Box::new(Box::new(Meter { at: 5 })) };
    println!("field {}", holder.boxed.read());

    let empty: Box<Box<dyn Probe>> = Box::new(Box::new(Empty));
    println!("empty {}", empty.read());

    let deep: Box<Box<Box<dyn Probe>>> = Box::new(Box::new(Box::new(Empty)));
    println!("empty deep {}", deep.read());

    println!("temporary {}", make(8).read());
    println!("done");
}
