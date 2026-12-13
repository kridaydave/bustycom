struct Shelf {
    names: Vec<String>,
    id: i64,
}

fn fill(n: i64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < n {
        out.push("row".to_string());
        i = i + 1;
    }
    out
}

fn main() {
    let mut names: Vec<String> = Vec::new();
    names.push(String::from("ada"));
    names.push("bob".to_string());
    names.push("cy".into());
    println!("len {} cap {}", names.len(), names.capacity() >= 3);

    println!("first {} second {}", names[0], names[1].len());
    println!("same {}", names[0] == "ada");

    let mut total = 0;
    for name in &names {
        total = total + name.len() as i64;
    }
    println!("by ref {}", total);
    let mut seen = 0;
    for name in names.iter() {
        seen = seen + name.len() as i64;
    }
    println!("iter {}", seen);

    println!("join {}", names.join(", "));
    let mut other: Vec<String> = vec![String::from("ada"), "bob".to_string(), "cy".into()];
    println!("equal {} diff {}", names == other, names != other);
    other.push("dee".to_string());
    println!("longer {}", names == other);

    let last = other.pop().unwrap();
    println!("popped {} left {}", last, other.len());
    let mut grown: Vec<String> = fill(2);
    grown.extend(vec!["extra".to_string()]);
    println!("extended {} {}", grown.len(), grown[2]);
    grown.clear();
    println!("cleared {}", grown.len());

    let fixed: [String; 3] = [String::from("a"), "bb".to_string(), "ccc".into()];
    println!("array {} {} {}", fixed.len(), fixed[1], fixed.join("-"));
    let mut fixed_total = 0;
    for part in &fixed {
        fixed_total = fixed_total + part.len() as i64;
    }
    println!("array by ref {}", fixed_total);

    let shelf = Shelf { names: fill(2), id: 7 };
    println!("shelf {} {}", shelf.id, shelf.names.len());
    let empty: Vec<String> = Vec::new();
    println!("empty [{}]", empty.join(","));

    let mut round = 0;
    let mut live = 0;
    while round < 5 {
        let mut batch: Vec<String> = fill(3);
        batch.push("tail".to_string());
        live = live + batch.len() as i64;
        round = round + 1;
    }
    println!("batches {}", live);
}
