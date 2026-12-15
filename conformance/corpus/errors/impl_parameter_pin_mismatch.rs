// kind = "error"
// code = "E0271"
// notes = "rustc resolves the binding and refuses with E0271 (`<Vec<i64> as Widget>::Item == i64`); this build emits the same code and names both types."
//
// A binding written on an impl's own parameter is a promise about the argument:
// The row below asks `I: Widget<Item, T>` (colon before `T`), which says that for
// every type it is selected at, `T` *is* `I`'s `Widget::Item`. `Vec<i64>` binds that
// item to `u8`, and the binding below already pins `T` to `i64`, so the two
// disagree and there is no instantiation of the row.
//
// A selection that read the row's trait bounds alone (`I: Widget`, `T: Show`) and
// never the binding accepted this program: `T` was already settled by the subject,
// so the binding was the only place left that could disagree and nothing compared
// it.
// ---
trait Widget {
    type Item;
    fn w(&self) -> i64;
}

impl Widget for Vec<i64> {
    type Item = u8;
    fn w(&self) -> i64 {
        0
    }
}

trait Show {
    fn s(&self) -> i64;
}

impl Show for i64 {
    fn s(&self) -> i64 {
        1
    }
}

trait Marked {
    fn m(&self) -> i64 {
        5
    }
}

struct S<I, T> {
    i: I,
    t: T,
}

impl<I, T> Marked for S<I, T>
where
    I: Widget<Item = T>,
    T: Show,
{
}

trait Holder {
    type Out: Marked;
}

impl Holder for Vec<i64> {
    type Out = S<Vec<i64>, i64>;
}

fn main() {
    println!("{}", 4 + 3);
}
