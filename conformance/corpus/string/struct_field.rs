// kind = "pass"
// stdout = "[rows x3]\nrows x3\nrows\n"
// exit = 0
//
// A `String` in a struct field, a method that builds and returns one, and `Display` for the struct reached from `println!`.
// ---
use core::fmt::{self, Display};

struct Report {
    label: String,
    count: i64,
}

impl Report {
    fn line(&self) -> String {
        let mut out = String::from(self.label.as_str());
        out.push_str(" x");
        let digits = "0123456789";
        let n = self.count;
        for c in digits.chars() {
            if c as u32 == n as u32 + 48 {
                out.push(c);
            }
        }
        out
    }
}

impl Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "[{}]", self.line());
        Ok(())
    }
}

fn main() {
    let r = Report { label: String::from("rows"), count: 3 };
    println!("{}", r);
    println!("{}", r.line());
    let moved = r.label;
    println!("{}", moved);
}
