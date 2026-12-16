// `Copy` promised by a *supertrait* of a parameter's bound. `T: Num` with
// `trait Num: Copy` is `T: Copy` in rustc — the promise travels down the bound
// chain, not only from a `Copy` written on the parameter — so a value of `T` may
// be read twice here. Before this case the body was E0382 `use of moved value`,
// because the checker read the parameter's *own* marker list and a marker keeps no
// impl row to be found by anything else.
//
// Two depths, so the walk is not one supertrait level wide: `Small: Num: Copy`. And
// `twice_copy` writes the marker outright, which materialises the `Copy` row before
// the declarations below are read — the one thing that must not decide the answer,
// because the same promise has to hold whether or not some other item in the crate
// happened to name `Copy` first.
trait Num: Copy {}

trait Small: Num {}

impl Num for u8 {}

impl Num for i64 {}

impl Num for u16 {}

impl Small for u16 {}

fn twice_copy<T: Copy>(x: T) -> T {
    x
}

fn twice<T: Num>(x: T) -> (T, T) {
    (x, x)
}

fn thrice<T: Small>(x: T) -> (T, T, T) {
    (x, x, x)
}

fn main() {
    let (a, b) = twice(3u8);
    let (c, d, e) = thrice(4u16);
    let (f, g) = twice(-7i64);
    println!("{} {} {} {} {} {} {}", a, b, c, d, e, f, g);
    println!("{}", twice_copy(a));
}
