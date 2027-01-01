use crate::{environment::*, error::*, expr::*};

// KIM: word eval, list eval, partial application
//      @, @@, () -> @,
//      define, ratify.

pub fn eval(
    (nested_lists, envs): (Vec<Vec<Expr>>, &mut Vec<Environment>),
) -> Result<Vec<Expr>, RatifyError> {
    let mut nested_lists = nested_lists.clone();
    let mut env_depth = 0;
    let mut list_depth = 0;
    while !nested_lists[0].is_empty() {
        break;
        let expr = nested_lists[list_depth].remove(0);

        match expr {
            Expr::Word(word) => {
                if word == "@" || word == "@@" {
                    todo!()
                } else {
                    envs[env_depth].stack.push(Expr::Word(word));
                }
            }
            Expr::List(mut list) => {}
            _ => envs[env_depth].stack.push(expr),
        }
    }

    //Ok(envs[0].stack.clone())
    Ok(nested_lists[0].clone())
}

fn call() {
    // todo!()
}
