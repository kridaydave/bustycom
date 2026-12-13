//! The caller's expectation settling a call's own generic parameter: `id("x".into())`
//! is checked at the `T` the binding's `String` settled, not against an open
//! variable — which is the difference between compiling and refusing the `into`
//! with E0599. The same reading covers a bounded parameter and a container's
//! payload; a closure's return type is not settled this way yet
//! (`Some(1u8).map(|v| v.into())`), and that refusal is named at the `into`.
fn id<T>(value: T) -> T {
    value
}

fn doubled<T: From<u8>>(value: T) -> T {
    value
}

fn first() -> Result<String, ()> {
    Ok("y".into())
}

struct Wrap {
    value: u16,
}

fn prefix_of(value: Result<String, ()>) -> String {
    match value {
        Ok(text) => text,
        Err(_) => "none".to_string(),
    }
}

fn main() {
    let text: String = id("x".into());
    let wide: u16 = doubled(1u8.into());
    let wrapped = Wrap { value: 1u8.into() };
    let payload: Result<(), String> = Err("bad".into());
    let held: Option<u16> = Some(1u8.into());
    let head = prefix_of(first());
    println!("[{}] {} {} {} {} [{}]", text, wide, wrapped.value, payload.is_err(), held.is_some(), head);
}
