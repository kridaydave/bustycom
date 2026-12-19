pub struct Pound;

macro_rules! Token {
    [#] => {
        Pound
    };
}

pub struct Attribute {
    pub pound_token: Token![#],
    pub name: &'static str,
}

impl Attribute {
    pub fn render(&self) -> String {
        let _ = &self.pound_token;
        format!("[{}]{}", "#", self.name)
    }
}
