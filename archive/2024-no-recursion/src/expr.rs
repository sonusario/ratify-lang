use crate::function::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Word(String),
    String(String),
    Number(i32),
    Stack(Vec<Expr>),
    List(Vec<Expr>),
    Anon(Function),
}
