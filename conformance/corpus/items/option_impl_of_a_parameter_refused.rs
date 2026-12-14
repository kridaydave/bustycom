// kind = "refuse"
// code = "BUSTY002"
// phrase = "a trait `impl` for Option<{type parameter}>"
// stdout = "5\n"
// exit = 0
//
// `impl<T: Mk> Mk for Option<T>` stays refused. The option's *payload* is a shape
// this build now spells — `Option<K>` in a signature landed, and
// `items/option_of_a_parameter.rs` runs it — but a trait impl whose self type is an
// option of the impl's own parameter is a different question and is still refused
// at the header, naming the shape. `stdout` is what rustc prints.
// ---
trait Mk {
    fn mk(&self) -> i64;
}

struct Val(i64);

impl Mk for Val {
    fn mk(&self) -> i64 {
        self.0
    }
}

impl<T: Mk> Mk for Option<T> {
    fn mk(&self) -> i64 {
        5
    }
}

fn main() {
    let o = Some(Val(3));
    println!("{}", o.mk());
}
