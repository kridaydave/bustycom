//! Trait objects: a `dyn` value is two words — the value's address and its
//! vtable's — and a method on one is a slot in that table rather than a name
//! resolved at compile time.
//!
//! Three spellings of one shape: `&dyn Trait` and `&mut dyn Trait` parameters,
//! and `Box<dyn Trait>` which owns its value. `Shape: Named` is a supertrait, so
//! `dyn Shape`'s table carries `Named::name` beside `Shape`'s own two methods —
//! the flattened table is what makes `s.name()` on a `Shape` object dispatch at
//! all. The `Drop` impl on one concrete type is the evidence that the table's
//! slot 0 reaches the concrete type's glue: nothing at this site names `Marker`.

trait Named {
    fn name(&self) -> i64;
}

trait Shape: Named {
    fn area(&self) -> i64;
    fn grow(&mut self) -> i64;
}

struct Square {
    side: i64,
}

struct Rect {
    w: i64,
    h: i64,
}

struct Marker {
    id: i64,
}

impl Named for Square {
    fn name(&self) -> i64 {
        1
    }
}

impl Named for Rect {
    fn name(&self) -> i64 {
        2
    }
}

impl Shape for Square {
    fn area(&self) -> i64 {
        self.side * self.side
    }

    fn grow(&mut self) -> i64 {
        self.side = self.side + 1;
        self.side
    }
}

impl Shape for Rect {
    fn area(&self) -> i64 {
        self.w * self.h
    }

    fn grow(&mut self) -> i64 {
        self.w = self.w + 1;
        self.area()
    }
}

impl Named for Marker {
    fn name(&self) -> i64 {
        3
    }
}

impl Shape for Marker {
    fn area(&self) -> i64 {
        self.id
    }

    fn grow(&mut self) -> i64 {
        self.id
    }
}

impl Drop for Marker {
    fn drop(&mut self) {
        println!("drop marker {}", self.id);
    }
}

fn describe(s: &dyn Shape) -> i64 {
    s.name() * 100 + s.area()
}

fn enlarge(s: &mut dyn Shape) -> i64 {
    s.grow();
    s.area()
}

fn main() {
    let square = Square { side: 3 };
    let rect = Rect { w: 4, h: 5 };
    println!("{}", describe(&square));
    println!("{}", describe(&rect));

    let mut square = Square { side: 2 };
    println!("{}", enlarge(&mut square));
    // The borrow wrote through the object, so the local behind it changed too.
    println!("{}", square.side);

    let mut rect = Rect { w: 1, h: 6 };
    println!("{}", enlarge(&mut rect));

    // An object that owns its value: the two words point into the allocation, and
    // the drop at the end of this block is dispatched through the table.
    let owned: Box<dyn Shape> = Box::new(Marker { id: 7 });
    println!("{}", owned.name() * 100 + owned.area());
    {
        let inner: Box<dyn Shape> = Box::new(Marker { id: 9 });
        println!("{}", inner.name() * 10 + inner.area());
    }
    println!("after the inner box");
}
