use std::fmt;

pub struct Value(pub f64);

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct Digits {
            count: usize,
        }
        impl fmt::Write for Digits {
            fn write_str(&mut self, fragment: &str) -> fmt::Result {
                self.count += fragment.len();
                Ok(())
            }
        }
        let mut digits = Digits { count: 0 };
        fmt::Write::write_str(&mut digits, "1.5")?;
        write!(formatter, "{}, {} digits", self.0, digits.count)
    }
}

pub fn described() -> Value {
    Value(1.5)
}
