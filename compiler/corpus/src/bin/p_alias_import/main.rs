// `use m::Pair;` binds a type alias in the type namespace and a use expands
// through it: `Pair<i32>` is `(i32, i32)`. This used to refuse (BUSTY002, "an
// import of the type alias"); it is supported now, so the case is a program
// whose output the differential test pins against rustc.
mod m {
    pub type Pair<T> = (T, T);
}
use m::Pair;
fn main() {
    let p: Pair<i32> = (3, 4);
    println!("{} {}", p.0, p.1);
}
