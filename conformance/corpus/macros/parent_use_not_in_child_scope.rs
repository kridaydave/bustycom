// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// a `use` in a parent module is not inherited by its child: only the trait the
// child itself has in scope supplies a method of the name both traits declare
// ---
mod parent_ext {
    pub trait Ext {
        fn tag(&self) -> u8;
    }
    impl Ext for u8 {
        fn tag(&self) -> u8 {
            1
        }
    }
}
use parent_ext::Ext as _;

mod inner {
    trait Own {
        fn tag(&self) -> u8;
    }
    impl Own for u8 {
        fn tag(&self) -> u8 {
            2
        }
    }
    pub fn call(x: u8) -> u8 {
        x.tag()
    }
}

fn main() {
    println!("{}", inner::call(0));
}
