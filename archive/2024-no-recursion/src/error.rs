pub enum RatifyError {
    UnexpectedParen,
    UnexpectedEOF((usize, char)),
}

impl RatifyError {
    pub fn notify(self) {
        println!("Unable to evaluate input:");
        match self {
            RatifyError::UnexpectedParen => println!("\tUnexpected ')'"),
            RatifyError::UnexpectedEOF((depth, expected)) => {
                println!("\tUnexpected EOF. Expected {depth} closing '{expected}'.");
            }
        }
    }
}
