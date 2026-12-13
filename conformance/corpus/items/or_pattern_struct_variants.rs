// kind = "pass"
// stdout = "moved 3\nidle again\n"
// exit = 0
//
// Two struct-variant alternatives of one arm binding the same field name, in
// both orders: the arm is one body reached from either variant, and both arms
// together cover the enum.
// ---
enum Event {
    Click { x: i32 },
    Move { x: i32 },
    Idle,
}

fn main() {
    let event = Event::Click { x: 3 };
    match event {
        Event::Click { x } | Event::Move { x } => println!("moved {}", x),
        Event::Idle => println!("idle"),
    }
    let idle = Event::Idle;
    match idle {
        Event::Idle => println!("idle again"),
        Event::Click { x } | Event::Move { x } => println!("moved {}", x),
    }
}
