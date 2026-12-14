// kind = "pass"
// stdout = "Some(6)\n6 false\ntrue\n0 true\n"
// exit = 0
//
// The shape a builder reads its own optional text through: `self.about.as_ref()`
// behind `&self`. The field owns a buffer, so a read of the field's value is a
// move out of a borrow — the borrow must name the payload where it lives, which
// is what `as_ref` does and what `Option<&String>` is as a return type.
// ---
struct Cfg {
    name: Option<String>,
    tag: Option<String>,
}

impl Cfg {
    fn name(&self) -> Option<&String> {
        self.name.as_ref()
    }
    fn name_len(&self) -> usize {
        self.name.as_ref().map(|n| n.len()).unwrap_or(0)
    }
    fn has_tag(&self) -> bool {
        self.tag.as_ref().is_some()
    }
}

fn main() {
    let cfg = Cfg { name: Some(String::from("widget")), tag: None };
    println!("{:?}", cfg.name().map(|n| n.len()));
    println!("{} {}", cfg.name_len(), cfg.has_tag());
    let bare = Cfg { name: None, tag: Some(String::from("dev")) };
    println!("{:?}", bare.name().is_none());
    println!("{} {}", bare.name_len(), bare.has_tag());
}
