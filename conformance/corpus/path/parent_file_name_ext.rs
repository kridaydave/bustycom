// kind = "pass"
// stdout = "--- /a/b/\nparent=/a\nname=b\next=<none>\njoin=/a/b/x\n--- a//b\nparent=a\nname=b\next=<none>\njoin=a//b/x\n--- a/.\nparent=\nname=a\next=<none>\njoin=a/./x\n--- /.\nparent=<none>\nname=<none>\next=<none>\njoin=/./x\n--- ..\nparent=\nname=<none>\next=<none>\njoin=../x\n--- .hidden\nparent=\nname=.hidden\next=<none>\njoin=.hidden/x\n--- a..b\nparent=\nname=a..b\next=b\njoin=a..b/x\n--- a.\nparent=\nname=a.\next=\njoin=a./x\n"
// exit = 0
//
// The path edge cases `Components` decides, which a byte scan gets wrong: a
// trailing separator is not a component, `.` is not one at all, a root has no
// parent, a name of only dots has no extension, and the extension is the text
// after the last dot rather than the first.
// ---
use std::path::Path;

fn show(label: &str, value: Option<&str>) {
    match value {
        Some(v) => println!("{}={}", label, v),
        None => println!("{}=<none>", label),
    }
}

fn main() {
    let cases = ["/a/b/", "a//b", "a/.", "/.", "..", ".hidden", "a..b", "a."];
    let mut i = 0;
    while i < cases.len() {
        let path = Path::new(cases[i]);
        println!("--- {}", cases[i]);
        match path.parent() {
            Some(parent) => println!("parent={}", parent.display()),
            None => println!("parent=<none>"),
        }
        match path.file_name() {
            Some(name) => show("name", name.to_str()),
            None => println!("name=<none>"),
        }
        match path.extension() {
            Some(ext) => show("ext", ext.to_str()),
            None => println!("ext=<none>"),
        }
        println!("join={}", path.join("x").display());
        i = i + 1;
    }
}
