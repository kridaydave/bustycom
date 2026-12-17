// kind = "pass"
// stdout = "q\n7\n"
// exit = 0
//
// `Self` in an `impl` header's own trait arguments: `impl<T>
// IntoResettable<Self> for Resettable<T>` names the whole instantiation, and
// `impl IntoResettable<Resettable<char>> for char` is the shape clap writes. This build read the header's
// arguments before it knew the type the block was for, so `Self` there was "can't
// use `Self` outside of an impl or trait" — four of clap_builder's refusals, its
// `impl IntoResettable<Self> for char`/`usize`/`ArgAction`/`&'static str` rows.
//
// Each line is one instantiation reached through the trait's method with the
// receiver's own type settling the argument, so the header's `Self` decides which
// impl the call selects: a build that read `Self` as the trait's own parameter, or
// dropped the argument, would refuse the call or answer a different impl's value.
// ---
trait IntoResettable<T> {
    fn into_resettable(self) -> T;
}

struct Resettable<T> {
    value: Option<T>,
}

impl<T> IntoResettable<Resettable<T>> for Resettable<T> {
    fn into_resettable(self) -> Resettable<T> {
        self
    }
}

impl IntoResettable<Resettable<char>> for char {
    fn into_resettable(self) -> Resettable<char> {
        Resettable { value: Some(self) }
    }
}

impl IntoResettable<Resettable<u8>> for u8 {
    fn into_resettable(self) -> Resettable<u8> {
        Resettable { value: Some(self) }
    }
}

fn main() {
    let letter: Resettable<char> = 'q'.into_resettable();
    println!("{}", letter.value.unwrap_or('x'));
    let number: Resettable<u8> = 7u8.into_resettable();
    println!("{}", number.value.unwrap_or(0));
}
