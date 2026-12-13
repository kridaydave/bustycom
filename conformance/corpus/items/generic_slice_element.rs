// kind = "pass"
// stdout = "7\nx\n"
// exit = 0
//
// A type parameter in a slice's element slot. `&[T]` is the one container whose
// element slot carries a mutability beside it, and it was unsubstituted like the
// other three, so `fn first<T: Copy>(xs: &[T])` called with `&[i64; 2]` was refused
// as "expected `&[{type parameter}]`, found `&[i64]`". A `char` is the second
// element here because a slice of anything the build names has to substitute.
// ---
fn first<T: Copy>(xs: &[T]) -> T { xs[0] }

fn main() {
    let a = [7i64, 8i64];
    println!("{}", first(&a));
    let b = ['x', 'y'];
    println!("{}", first(&b));
}
