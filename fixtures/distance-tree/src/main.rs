//! Convert a JSON array of records into CSV.
//!
//! The program is deliberately ordinary: a derived `Deserialize`, a derived
//! `Parser`, `serde_json::from_reader`, `csv::Writer`, an `anyhow::Result`. Those
//! four uses are what make the dependency tree below worth attempting — a
//! compiler that only builds its own corpus has not been asked to read a
//! `serde` derive expansion, and that expansion is the first wall a real tree
//! meets.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use serde::{Deserialize, Serialize};

#[derive(Debug, Parser)]
#[command(name = "json2csv", about = "Convert a JSON array of records into CSV")]
struct Args {
    /// The JSON file to read; `-` reads standard input.
    #[arg(default_value = "-")]
    input: String,
    /// Where the CSV goes; `-` writes standard output.
    #[arg(short, long, default_value = "-")]
    output: String,
    /// A record field to keep. Repeated, order preserved; default keeps all.
    #[arg(long = "field")]
    fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    id: u64,
    name: String,
    score: f64,
    #[serde(default)]
    tags: Vec<String>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let reader: Box<dyn std::io::Read> = if args.input == "-" {
        Box::new(std::io::stdin().lock())
    } else {
        let path = PathBuf::from(&args.input);
        Box::new(BufReader::new(
            File::open(&path).with_context(|| format!("opening {}", path.display()))?,
        ))
    };

    let records: Vec<Record> = serde_json::from_reader(reader).context("reading JSON records")?;
    let columns: Vec<String> = if args.fields.is_empty() {
        vec!["id".to_owned(), "name".to_owned(), "score".to_owned(), "tags".to_owned()]
    } else {
        args.fields.clone()
    };

    let sink: Box<dyn std::io::Write> = if args.output == "-" {
        Box::new(std::io::stdout().lock())
    } else {
        Box::new(BufWriter::new(
            File::create(&args.output)
                .with_context(|| format!("creating {}", args.output))?,
        ))
    };

    let mut writer = csv::Writer::from_writer(sink);
    writer.write_record(columns.iter())?;
    for record in &records {
        let mut row: Vec<String> = Vec::with_capacity(columns.len());
        for column in &columns {
            row.push(match column.as_str() {
                "id" => record.id.to_string(),
                "name" => record.name.clone(),
                "score" => format!("{:.3}", record.score),
                "tags" => record.tags.join("|"),
                other => anyhow::bail!("unknown field `{other}`"),
            });
        }
        writer.write_record(&row)?;
    }

    writer.flush()?;
    Ok(())
}
