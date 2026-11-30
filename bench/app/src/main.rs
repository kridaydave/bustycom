use anyhow::Result;
use rustc_numbers_app::{Event, by_kind, encode_events, normalize, parse_events, report};

fn main() -> Result<()> {
    let text = normalize("  rustc   numbers \n are\t fun  ")?;
    let events: Vec<Event> = (0..1_000)
        .map(|i| {
            Event::new(
                i,
                if i % 3 == 0 { "build" } else { "check" },
                (i as f64 / 999.0).sqrt(),
            )
        })
        .collect();
    let json = encode_events(&events)?;
    let decoded = parse_events(&json)?;
    println!("text={text:?}");
    println!(
        "decoded={} kinds={}",
        decoded.len(),
        by_kind(&decoded).len()
    );
    print!("{}", report(&decoded));
    Ok(())
}
