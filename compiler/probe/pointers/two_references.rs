// A struct reached through a reference to a reference: field and method access two deep.
struct Settings {
    name: &'static str,
    retries: u32,
}
fn describe(deep: &&Settings) -> &'static str {
    deep.name
}
fn main() {
    let settings = Settings { name: "svc", retries: 3 };
    let first = &settings;
    let second = &first;
    println!("{} {}", first.name, second.retries);
    println!("{}", describe(second));
    let nums = vec![10, 20];
    let outer = &nums;
    let inner = &outer;
    println!("{} {} {}", inner.len(), inner[1], (*outer)[0]);
    let text = String::from("deep");
    let a = &text;
    let b = &a;
    println!("{} {}", b.len(), (*a).chars().count());
}
