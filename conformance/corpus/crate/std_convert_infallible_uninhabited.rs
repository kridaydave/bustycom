// kind = "pass"
// stdout = "9\n4\n11\n"
// exit = 0
//
// `core::convert::Infallible` as an empty enum, not only as a name: a `match`
// whose `Err` arm is the one an uninhabited payload makes unreachable is
// exhaustive in rustc, so a `match` over a `Result<T, Infallible>` that names
// only `Ok(..)` compiles and the arm nothing can reach is absent. anyhow's
// `impl<T> Context<T, Infallible> for Option<T>` is written that way.
//
// The dead-variant question is asked of the type *with* its arguments: a
// declared `Result<T, E>` is inhabited — `E` could be anything — while
// `Result<u8, Infallible>` is not, and the third `impl` below matches over a
// payload that is still a parameter, which is why its `Err` arm stays required.
//
// The first two lines used to be `E0004 non-exhaustive patterns:
// Result::Err not covered` / `Decision::No not covered`, because the walk that
// answers a `match` counted every declared variant rather than every reachable
// one.
// ---
use core::convert::Infallible;

struct Answer<T, E> {
    value: Result<T, E>,
}

impl<T> Answer<T, Infallible> {
    fn unwrap_ok(self) -> T {
        match self.value {
            Ok(value) => value,
        }
    }
}

enum Decision {
    Yes(u8),
    No(Infallible),
}

fn decide(decision: Decision) -> u8 {
    match decision {
        Decision::Yes(value) => value,
    }
}

fn main() {
    let answer: Answer<u8, Infallible> = Answer { value: Ok(9) };
    println!("{}", answer.unwrap_ok());

    println!("{}", decide(Decision::Yes(4)));

    let result: Result<u16, Infallible> = Ok(11);
    let value: u16 = match result {
        Ok(value) => value,
    };
    println!("{}", value);
}
