// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
// A public generic function whose body hands an `Fn`-bounded parameter to a closure
// is checked once with its parameters open, for the body side file. The closure's
// shim cannot be lowered to MIR at an open parameter, so the enclosing body is
// withheld rather than failing the crate; the generic method instantiated below
// still runs.
struct Arg {
    id: u32,
}

struct Command {
    args: Vec<Arg>,
}

pub fn two_args_of<F>(command: &Command, condition: F) -> usize
where
    F: Fn(&Arg) -> bool,
{
    command.args.iter().filter(|a: &&Arg| condition(a)).count()
}

impl Command {
    pub fn two_groups_of<F>(&self, condition: F) -> usize
    where
        F: Fn(&Arg) -> bool,
    {
        self.args.iter().filter(|a| condition(a)).count()
    }
}

fn main() {
    let command = Command { args: vec![Arg { id: 1 }, Arg { id: 2 }, Arg { id: 3 }] };
    println!("{}", command.two_groups_of(|a| a.id > 1));
}
