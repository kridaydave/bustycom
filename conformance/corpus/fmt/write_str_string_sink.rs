// kind = "pass"
// stdout = "<row:*>!\nab\n"
// exit = 0
//
// `impl core::fmt::Write for String`: rustc's in-memory sink, and the receiver a
// `Display` body renders into when it has to build text before handing it on.
// Every `?` here answers the `fmt::Result` rustc's trait method answers — three
// `write_str` and two `write_char` on the `String`, then the formatter's own
// `write_str` and a `write_char` tail — so a build whose `write_str` answers `()`
// fails to typecheck the first `?` instead of printing this line.
// ---
use core::fmt;
use core::fmt::Write;

struct Tagged {
    name: &'static str,
    mark: char,
}

impl fmt::Display for Tagged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut buf = String::new();
        buf.write_str("<")?;
        buf.write_str(self.name)?;
        buf.write_char(':')?;
        buf.write_char(self.mark)?;
        buf.write_str(">")?;
        f.write_str(buf.as_str())?;
        f.write_char('!')
    }
}

struct Two;

impl fmt::Display for Two {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut buf = String::new();
        let first = buf.write_str("a");
        match first {
            Ok(_) => {}
            Err(_) => return f.write_str("failed"),
        }
        buf.write_str("b")?;
        f.write_str(buf.as_str())
    }
}

fn main() {
    println!("{}", Tagged { name: "row", mark: '*' });
    println!("{}", Two);
}
