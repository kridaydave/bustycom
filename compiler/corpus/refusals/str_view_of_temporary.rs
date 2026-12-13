// A `&str` view of a temporary, held past the statement that built the value it
// views: `Holder { .. }.name()` points into the `String` field of a value that is
// freed at the end of the `let`, so rustc refuses the program with E0716
// ("temporary value dropped while borrowed"). This build checks no lifetimes, so it
// names the shape instead: a borrowed receiver that is not a place is a temporary
// it cannot keep alive. The rule is the one the slice form states
// (`refusals/slice_view_of_temporary`), read over the other shape a view has; the
// matching half is `conformance/corpus/items/str_return_views`, where the receiver
// is a binding and the view is accepted.
struct Holder {
    text: String,
}

impl Holder {
    fn name(&self) -> &str {
        self.text.as_str()
    }
}

fn main() {
    let s = Holder { text: String::from("body") }.name();
    println!("{}", s);
}
