//! An object a call builds and a dispatch consumes with no binding in between:
//! `make(2).show()`. The pair the call returned is named by nothing after the
//! call, so the dispatch is its last use and the table's slot 0 releases the
//! allocation right there — the destructor prints before the value the dispatch
//! answered, which is rustc's order for a temporary consumed inside one statement.
//!
//! A receiver that is a binding is the binding's to drop, borrowed twice and
//! released once at the end of the scope, and a `&dyn` argument is a borrow of a
//! local that is never released by the dispatch at all.

trait Show {
    fn show(&self) -> i64;
}

struct A {
    v: i64,
}

impl Drop for A {
    fn drop(&mut self) {
        println!("drop A {}", self.v);
    }
}

impl Show for A {
    fn show(&self) -> i64 {
        self.v
    }
}

fn make(v: i64) -> Box<dyn Show> {
    Box::new(A { v })
}

fn show_it(s: &dyn Show) -> i64 {
    s.show()
}

fn main() {
    // Two dispatches through one binding: a borrow each, one release at the end.
    let a = make(1);
    let x = a.show();
    let y = a.show();
    println!("{} {}", x, y);

    // A temporary: the allocation is released after the call that dispatched it.
    let z = make(2).show();
    println!("{}", z);

    // A borrowed concrete value: no allocation to release.
    let c = A { v: 3 };
    println!("{}", show_it(&c));

    // A temporary in statement position, released by the statement.
    make(5);

    // The panic exit is not reached here: this program ends and its two
    // remaining bindings are dropped in reverse declaration order.
    println!("done");
}
