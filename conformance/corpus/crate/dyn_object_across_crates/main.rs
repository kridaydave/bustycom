// kind = "pass"
// stdout = "301020\nexpected 2\n"
// exit = 0
//
// A trait object of a **dependency's** trait, built by this crate and called through.
// Three things were separately broken and are pinned together because they are one
// layout:
//
// * `e.weight()` on a `&dyn shape::Shape` was `E0599` — the image carried the
//   declaration's method *names* and no signatures, so a dependent had nothing to type
//   the call from and no order to lay the table out by (`BUSTYMETA22` carries both);
// * `format!("{}", e)` on a `&dyn shape::Expected` was `E0277 dyn Expected doesn't
//   implement Display`, because the `impl Display for dyn Expected + '_` in the
//   dependency was dropped on the way out (the writer had no spelling for an impl whose
//   self type is an object, and the reader none for `dyn Path`) and because an object
//   impl is a **static** call, not a slot in the object's own table;
// * the slots have to agree. `out_of_order` calls the third method first and prints
//   `301020`, so a table shifted by one answers `100020` or garbage rather than the
//   right bytes — and `Shape` declares a `where Self: Sized` method between `twenty`
//   and `thirty`, which takes no slot. A single-method trait could not tell a correct
//   layout from a shifted one; this one can.
//
// The body of the dependency's `Display` dispatches through the object it was handed,
// which is the pair this crate built when it coerced `&T` — so the answer also says the
// vtable and the dispatching body agree.
// ---
use shape::{Expected, Shape};

struct T;

impl Shape for T {
    fn ten(&self) -> u32 {
        10
    }
    fn twenty(&self) -> u32 {
        20
    }
    fn thirty(&self) -> u32 {
        30
    }
}

impl Expected for T {
    fn weight(&self) -> u32 {
        2
    }
}

fn out_of_order(s: &dyn Shape) -> u32 {
    s.thirty() * 10000 + s.ten() * 100 + s.twenty()
}

fn formatted(e: &dyn Expected) -> String {
    format!("{}", e)
}

fn main() {
    let t = T;
    println!("{}", out_of_order(&t));
    println!("{}", formatted(&t));
}
