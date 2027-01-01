/*
    Things to consider:
    For future parallelism I'd imagine that there should be a shared copy
    of the environment function map and any pieces of code that can run
    concurrently should have there own copy of the part of the stack they will
    operate on. Thus the environment should not be mutably handed off to each
    function for manipulation, as there cannot safely be multiple mutable
    references.
*/

use std::collections::HashMap;

use crate::{expr::*, function::*};

pub struct Environment {
    pub stack: Vec<Expr>,
    pub function_map: HashMap<String, Function>,
}

impl Environment {
    pub fn new() -> Environment {
        Environment {
            stack: Vec::new(),
            function_map: HashMap::new(),
        }
    }
}
