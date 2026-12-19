// A type that answers a method itself while also `Deref`-ing to `str` — clap's
// `builder::Str` (`as_str` inherent, `Deref<Target = str>`) behind the three
// `Command` bodies that read it. The receiver's own methods are looked up before any
// `Deref<Target = str>` step is taken, for every type; the rewrite to the text view
// used to run first and `a.0.as_str()` was refused on the `&str` it produced (E0599 at
// `builder/command.rs:3851`). The closure parameter's tuple is the same fact from the
// other side: `|a| a.0.as_str()` over `Vec<(Str, bool)>` binds `a` as the pair.
pub struct Str { name: Inner }

pub struct Inner(&'static str);

impl Inner {
    fn as_str(&self) -> &str { self.0 }
}

impl Str {
    pub fn from_static_ref(name: &'static str) -> Self { Self { name: Inner(name) } }
    pub fn as_str(&self) -> &str { self.name.as_str() }
}

impl std::ops::Deref for Str {
    type Target = str;
    fn deref(&self) -> &str { self.as_str() }
}

struct Command { aliases: Vec<(Str, bool)>, short_flag_aliases: Vec<(char, bool)> }

impl Command {
    fn get_visible_aliases(&self) -> impl Iterator<Item = &str> + '_ {
        self.aliases.iter().filter(|(_, vis)| *vis).map(|a| a.0.as_str())
    }
    fn get_all_aliases(&self) -> impl Iterator<Item = &str> + '_ {
        self.aliases.iter().map(|a| a.0.as_str())
    }
    fn get_visible_short_flag_aliases(&self) -> impl Iterator<Item = char> + '_ {
        self.short_flag_aliases.iter().filter(|(_, vis)| *vis).map(|a| a.0)
    }
}

fn main() {
    let c = Command {
        aliases: vec![(Str::from_static_ref("visible"), true), (Str::from_static_ref("hidden"), false)],
        short_flag_aliases: vec![('v', true), ('h', false)],
    };
    println!("{} {} {}", c.get_visible_aliases().count(), c.get_all_aliases().count(), c.get_visible_short_flag_aliases().count());
    for a in c.get_visible_aliases() { println!("{a}"); }
}
