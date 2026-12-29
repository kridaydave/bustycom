#[derive(Clone)]
pub struct TokenStream(pub Vec<i32>);

impl TokenStream {
    pub fn new() -> TokenStream {
        TokenStream(Vec::new())
    }
}

pub trait ToTokens {
    fn to_tokens(&self, out: &mut TokenStream);

    fn to_token_stream(&self) -> TokenStream {
        let mut tokens = TokenStream::new();
        self.to_tokens(&mut tokens);
        tokens
    }

    fn into_token_stream(self) -> TokenStream
    where
        Self: Sized,
    {
        self.to_token_stream()
    }
}
