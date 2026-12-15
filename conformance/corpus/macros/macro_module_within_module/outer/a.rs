macro_rules! a_val {
    () => {
        6
    };
}

pub mod b;

pub fn f() -> i64 {
    a_val!() + deep_val!()
}
