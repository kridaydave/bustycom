use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    List(Vec<Value>),
    Map(BTreeMap<String, Value>),
}

impl Value {
    pub fn as_f64(&self) -> f64 {
        match self {
            Value::Int(v) => *v as f64,
            Value::Float(v) => *v,
            _ => 0.0,
        }
    }

    pub fn depth(&self) -> usize {
        match self {
            Value::List(items) => 1 + items.iter().map(Value::depth).max().unwrap_or(0),
            Value::Map(map) => 1 + map.values().map(Value::depth).max().unwrap_or(0),
            _ => 1,
        }
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(v) => {
                let _ = write!(out, "{v}");
            }
            Value::Int(v) => {
                let _ = write!(out, "{v}");
            }
            Value::Float(v) => {
                let _ = write!(out, "{v:.6}");
            }
            Value::Text(v) => {
                out.push('"');
                for c in v.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        _ => out.push(c),
                    }
                }
                out.push('"');
            }
            Value::List(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
            Value::Map(map) => {
                out.push('{');
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "\"{k}\":");
                    v.write_json(out);
                }
                out.push('}');
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Record {
    pub id: u64,
    pub name: String,
    pub score: f64,
    pub tags: Vec<String>,
    pub meta: BTreeMap<String, Value>,
}

impl Record {
    pub fn new(id: u64, name: &str, score: f64) -> Self {
        let mut meta = BTreeMap::new();
        meta.insert("source".to_string(), Value::Text("synthetic".to_string()));
        meta.insert("ok".to_string(), Value::Bool(score >= 0.5));
        Self {
            id,
            name: name.to_string(),
            score,
            tags: vec!["bench".to_string(), format!("bucket-{}", id % 8)],
            meta,
        }
    }

    pub fn to_value(&self) -> Value {
        let mut map = BTreeMap::new();
        map.insert("id".to_string(), Value::Int(self.id as i64));
        map.insert("name".to_string(), Value::Text(self.name.clone()));
        map.insert("score".to_string(), Value::Float(self.score));
        map.insert(
            "tags".to_string(),
            Value::List(self.tags.iter().cloned().map(Value::Text).collect()),
        );
        map.insert("meta".to_string(), Value::Map(self.meta.clone()));
        Value::Map(map)
    }
}

pub fn parse_pairs(input: &str) -> Result<BTreeMap<String, Value>, String> {
    let mut out = BTreeMap::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, raw) = line
            .split_once('=')
            .ok_or_else(|| format!("missing '=' in {line:?}"))?;
        let value = if raw == "null" {
            Value::Null
        } else if raw == "true" {
            Value::Bool(true)
        } else if raw == "false" {
            Value::Bool(false)
        } else if let Ok(v) = raw.parse::<i64>() {
            Value::Int(v)
        } else if let Ok(v) = raw.parse::<f64>() {
            Value::Float(v)
        } else {
            Value::Text(raw.trim_matches('"').to_string())
        };
        out.insert(key.trim().to_string(), value);
    }
    Ok(out)
}

pub fn top_n(records: &[Record], n: usize) -> Vec<&Record> {
    let mut refs: Vec<&Record> = records.iter().collect();
    refs.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    refs.truncate(n);
    refs
}

pub fn summarize(records: &[Record]) -> (f64, f64, usize, usize) {
    let sum: f64 = records.iter().map(|r| r.score).sum();
    let max = records
        .iter()
        .map(|r| r.score)
        .fold(f64::NEG_INFINITY, f64::max);
    let tags: usize = records.iter().map(|r| r.tags.len()).sum();
    let bytes: usize = records
        .iter()
        .map(|r| r.to_value().to_json().len())
        .sum();
    (sum, max, tags, bytes)
}
