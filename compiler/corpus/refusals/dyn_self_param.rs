// A method that names `Self` in a parameter: `&Self` is a reference to a type
// whose size a dispatch through a table cannot know, and rustc's rule is about
// `Self` in any position outside the receiver, not only the bare type. rustc
// refuses the trait itself with E0038, and so does this build — for `&dyn` and
// for `Box<dyn>` alike, because both go through the same object-safety check.
trait Same {
    fn same(&self, other: &Self) -> bool;
}

struct Point {
    n: i64,
}

impl Same for Point {
    fn same(&self, other: &Self) -> bool {
        self.n == other.n
    }
}

fn main() {
    let p = Point { n: 1 };
    let q = Point { n: 1 };
    let object: &dyn Same = &p;
    println!("{}", object.same(&q));
}
