// kind = "pass"
// stdout = "Some(\"1.2.3\")\nSome(\"2.0\")\nNone\n"
// exit = 0
//
// The shape `clap_builder` writes ten times: `Option<&str>` from a getter, then
// `or_else(|| self.other_getter())`. Both sides are the `Option<&T>` shape — a tag
// beside an address — and the answer is whichever side holds a payload, so the
// tag and the address pass through without either being rebuilt.
// ---
struct Cmd {
    version: Option<String>,
    long_version: Option<String>,
}

impl Cmd {
    fn get_version(&self) -> Option<&str> {
        self.version.as_ref().map(|s| s.as_str())
    }
    fn get_long_version(&self) -> Option<&str> {
        self.long_version.as_ref().map(|s| s.as_str())
    }
    fn version_string(&self) -> Option<&str> {
        self.get_version().or_else(|| self.get_long_version())
    }
}

fn main() {
    let a = Cmd { version: None, long_version: Some(String::from("1.2.3")) };
    println!("{:?}", a.version_string());
    let b = Cmd { version: Some(String::from("2.0")), long_version: Some(String::from("1.2.3")) };
    println!("{:?}", b.version_string());
    let c = Cmd { version: None, long_version: None };
    println!("{:?}", c.version_string());
}
