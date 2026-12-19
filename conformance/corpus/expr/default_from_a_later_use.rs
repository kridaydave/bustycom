// kind = "pass"
// stdout = "2 9\n4 abcd\n"
// exit = 0
//
// TLDR: an unannotated `let` whose initialiser is `Default::default()` takes its
// type from a *later* statement, which is rustc's whole-body inference, and the
// value it builds is the impl that type names. Both bindings below are settled by a
// `&mut` argument written after them, and one of the two is settled from inside a
// nested block.
//
// `clap_builder`'s `Command::_do_parse` is the shape: `let mut global_arg_vec =
// Default::default();` is followed by `self.get_used_global_args(&matcher, &mut
// global_arg_vec)`, whose second parameter is `&mut Vec<Id>`. A rule that settles a
// binding at its own statement refuses the program; a rule that answers
// `Default::default()` with *some* default compiles programs rustc rejects, which is
// why the two refusal cases beside this one pin the ambiguity and the unused binding
// by name.
//
// The vector half also pins the borrow of a place whose type is still open: `&mut
// ids` has to be a reference to the variable, not the one-word reference to a
// settled width, or the argument is `E0308` with `{generic}` in the sentence. The
// string half pins that the rule is not a rule about vectors.
// ---
struct Id {
    n: u32,
}

impl Id {
    fn new(n: u32) -> Id {
        Id { n }
    }
}

fn collect(into: &mut Vec<Id>, n: u32) {
    into.push(Id::new(n));
}

fn fill(into: &mut String, text: &str) {
    into.push_str(text);
}

fn main() {
    let mut ids = Default::default();
    let two = 2;
    if two == 2 {
        collect(&mut ids, 7);
    }
    collect(&mut ids, 9);
    println!("{} {}", ids.len(), ids[1].n);

    let mut text = Default::default();
    fill(&mut text, "ab");
    fill(&mut text, "cd");
    println!("{} {}", text.len(), text);
}
