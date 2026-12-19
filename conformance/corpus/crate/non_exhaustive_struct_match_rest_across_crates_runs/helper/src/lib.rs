#[non_exhaustive]
pub struct Config {
    pub width: i64,
    pub height: i64,
}

impl Config {
    pub fn new() -> Config {
        Config { width: 3, height: 4 }
    }
}
