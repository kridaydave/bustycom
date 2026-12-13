// kind = "pass"
// stdout = "running\nrunning\ndone\n"
// exit = 0
//
// `Step::Start | Step::Middle`: two unit variants in one arm. The arm is one
// body reached from either alternative, and the arm that follows covers the
// third variant, so the match is exhaustive without a `_`.
// ---
enum Step {
    Start,
    Middle,
    End,
}

fn name(step: Step) -> &'static str {
    match step {
        Step::Start | Step::Middle => "running",
        Step::End => "done",
    }
}

fn main() {
    println!("{}", name(Step::Start));
    println!("{}", name(Step::Middle));
    println!("{}", name(Step::End));
}
