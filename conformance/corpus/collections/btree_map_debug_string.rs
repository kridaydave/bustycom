// kind = "pass"
// stdout = "{}\n{}\n{\"a\": \"one\", \"b\": \"two\", \"héllo\": \"wörld\", \"line\\nbreak\": \"tab\\there\", \"quote\\\"back\\\\slash\": \"ctrl\\u{1}end\"}\n{\n    \"a\": \"one\",\n    \"b\": \"two\",\n    \"héllo\": \"wörld\",\n    \"line\\nbreak\": \"tab\\there\",\n    \"quote\\\"back\\\\slash\": \"ctrl\\u{1}end\",\n}\n{\"a\": \"one\", \"b\": \"two\", \"héllo\": \"wörld\", \"line\\nbreak\": \"tab\\there\", \"quote\\\"back\\\\slash\": \"ctrl\\u{1}end\"}\n"
// exit = 0
// ---
// `{:?}` and `{:#?}` of a `BTreeMap<String, String>`: key order, quoted and escaped keys and values, the empty table, and the direct `self.map.fmt(f)` a manual `Debug` impl writes.
use std::collections::BTreeMap;

struct Wrapper {
    map: BTreeMap<String, String>,
}

impl std::fmt::Debug for Wrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.map.fmt(f)
    }
}

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    println!("{:?}", m);
    println!("{:#?}", m);
    m.insert(String::from("b"), String::from("two"));
    m.insert(String::from("a"), String::from("one"));
    m.insert(String::from("line\nbreak"), String::from("tab\there"));
    m.insert(String::from("quote\"back\\slash"), String::from("ctrl\u{1}end"));
    m.insert(String::from("héllo"), String::from("wörld"));
    println!("{:?}", m);
    println!("{:#?}", m);
    let w = Wrapper { map: m.clone() };
    println!("{:?}", w);
}
