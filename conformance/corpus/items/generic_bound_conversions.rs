// kind = "pass"
// stdout = "Red(9) true\nhi\nhi\n"
// exit = 0
//
// The conversion traits as bounds: `T: Into<U>` read backwards through the
// one `From` impl whose target the position names, and `T: AsRef<str>` on a
// generic struct field read back out. Both are the shapes a colour or
// argument type takes when a crate stays generic over the conversion instead
// of naming the concrete type.
// ---
#[derive(Debug, PartialEq)]
enum Color {
    Red(u8),
    Green,
}

impl From<u8> for Color {
    fn from(v: u8) -> Color {
        if v == 1 {
            Color::Red(9)
        } else {
            Color::Green
        }
    }
}

fn conv<U, T: Into<U>>(x: T) -> U {
    x.into()
}

pub struct Wrap<T: AsRef<str>>(pub T);

impl<T: AsRef<str>> Wrap<T> {
    fn get(&self) -> &str {
        self.0.as_ref()
    }
}

fn main() {
    let c: Color = conv(1u8);
    println!("{:?} {}", c, c == Color::Red(9));
    let s: String = conv("hi");
    println!("{}", s);
    let w: Wrap<&str> = Wrap("hi");
    println!("{}", w.get());
}
