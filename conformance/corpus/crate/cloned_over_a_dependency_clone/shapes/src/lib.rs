#[derive(Clone)]
pub struct Position {
    pub byte: u64,
    pub line: u64,
}

impl Position {
    pub fn new(byte: u64, line: u64) -> Position {
        Position { byte, line }
    }
}
