trait Tr<'a> {
    fn get(&self) -> u8;
}

struct OnlyStatic(u8);

impl Tr<'static> for OnlyStatic {
    fn get(&self) -> u8 {
        self.0
    }
}

fn need<T: for<'a> Tr<'a>>(t: &T) -> u8 {
    t.get()
}

fn main() {
    println!("{}", need(&OnlyStatic(9)));
}
