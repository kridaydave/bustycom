// A `for` over a range *value*: `0..4` in the `in` position is the lowering, but a
// range held in a local is a struct this build walks no protocol over — there is
// no `IntoIterator` impl to call, and iterating the struct's two fields here
// would be the compiler inventing a desugaring rustc only performs through one.
fn main() {
    let r = 0..4;
    let mut total = 0;
    for i in r {
        total += i;
    }
    println!("{}", total);
}
