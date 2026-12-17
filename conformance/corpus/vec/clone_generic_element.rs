// kind = "pass"
// stdout = "[\"a\", \"b\"] [\"a\", \"b\"]\n[\"a\", \"b\"]\n[\"z\"]\n[1, 2]\n"
// exit = 0
// ---
// `Vec::clone` over an element that owns storage, and over the body's own element:
// rustc's `impl<T: Clone> Clone for Vec<T>` is a fresh buffer and one clone per
// element, which is `RcVec::make_owned`'s `Vec::clone(&self.inner)`.
fn duplicated<T: Clone>(v: &Vec<T>) -> Vec<T> {
    v.clone()
}

fn spelled_out(v: &Vec<String>) -> Vec<String> {
    Vec::clone(v)
}

fn owned(v: Vec<String>) -> Vec<String> {
    v.clone()
}

fn main() {
    let words = vec![String::from("a"), String::from("b")];
    let copy = duplicated(&words);
    println!("{:?} {:?}", words, copy);
    println!("{:?}", spelled_out(&words));
    println!("{:?}", owned(vec![String::from("z")]));
    let nums = vec![1u32, 2];
    println!("{:?}", duplicated(&nums));
}
