// kind = "pass"
// stdout = "4 9\n"
// exit = 0
//
// An associated type as a parameter's payload: the binding the `impl` gives is what
// the argument is checked against, and the second half shows a different `impl`
// answering the same function at another type. The same walk this unit extended
// normalises `ElemTy::Assoc` when it appears as a container element.
// ---
trait Has {
    type Item;
}

struct Bytes;
struct Words;

impl Has for Bytes {
    type Item = i64;
}

impl Has for Words {
    type Item = u16;
}

fn same<T: Has>(x: T::Item) -> T::Item {
    x
}

fn main() {
    println!("{} {}", same::<Bytes>(4i64), same::<Words>(9u16));
}
