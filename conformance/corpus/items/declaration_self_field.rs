// kind = "pass"
// stdout = "leaf 1\nroot 2\n"
// exit = 0
//
// `Self` inside a declaration's own field types: `struct Node { children:
// Vec<Self> }`. A field is resolved in the declaration's scope, which carried no
// `Self` at all, so the field read "can't use `Self` outside of an impl or trait"
// — clap_builder's `pub subcommands: Vec<Self>` on `Command`.
//
// The declaration's own type answers it, and only for a declaration with no type
// parameters: for a generic one `Self` is the *instantiation*, and the template
// standing in for it would be a different type downstream, so that shape keeps
// its refusal rather than guessing. The recursion here is the reason the field is
// a `Vec` and not a bare `Self`, and `count` walks two levels of it so a build
// that resolved the type but laid it out wrong would not print 2.
// ---
struct Node {
    name: String,
    children: Vec<Self>,
}

impl Node {
    fn count(&self) -> usize {
        let mut total = 1usize;
        for child in self.children.iter() {
            total += child.count();
        }
        total
    }
}

fn main() {
    let leaf = Node { name: String::from("leaf"), children: Vec::new() };
    println!("{} {}", leaf.name, leaf.count());
    let root = Node { name: String::from("root"), children: vec![leaf] };
    println!("{} {}", root.name, root.count());
}
