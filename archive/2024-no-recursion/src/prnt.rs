use crate::{error::RatifyError, expr::*};

pub fn prnt(exprs: Vec<Expr>) -> Result<(), RatifyError> {
    println!("{:?}", exprs);
    Ok(())
}
