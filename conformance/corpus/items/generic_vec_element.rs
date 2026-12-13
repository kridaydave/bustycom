// kind = "pass"
// stdout = "2\n1\ntrue\n"
// exit = 0
//
// A type parameter in a `Vec`'s element slot. `subst_shape` walked a parameter, an
// applied type and a reference, but never a container's element, so
// `fn vec_len<T>(v: Vec<T>)` called as `vec_len(vec![1i64, 2])` reached its body
// with `Vec<T>` still open and the call was refused "expected `{type parameter}`,
// found `i64`". The element is an `ElemTy`, and an `ElemTy` had no open form for the
// call's unsettled argument either, so `T` could not even be *inferred* from it:
// `ElemTy::GenVar` is that form, and `subst_element` is the one place an element is
// rebuilt. `Vec<Wrap<T>>` is here beside the bare parameter because an element can
// hold an instantiation of its own, which is the level the walk has to reach.
// ---
fn vec_len<T>(v: Vec<T>) -> usize { v.len() }

struct Wrap<T> { v: T }

fn wrap_len<T>(v: Vec<Wrap<T>>) -> usize { v.len() }

fn first_wrap<T: Copy>(v: Vec<Wrap<T>>) -> T { v[0].v }

fn main() {
    println!("{}", vec_len(vec![1i64, 2]));
    let mut w: Vec<Wrap<i64>> = Vec::new();
    w.push(Wrap { v: 3i64 });
    println!("{}", wrap_len(w));
    let mut p: Vec<Wrap<bool>> = Vec::new();
    p.push(Wrap { v: true });
    println!("{}", first_wrap(p));
}
