use std::collections::HashMap;
use std::collections::HashSet;
use std::hash::Hash;
use std::io::{self, BufRead,Write};
//use std::io::{stdin,stdout,Write};

#[derive(Clone)]
enum Expression {
    Stack(Vec<Expression>),
    List(Vec<Expression>),
    Word(String),
    Void
}


#[derive(Clone)]
struct Condout {
    cond: Vec<Expression>,
    out: Vec<Expression>
}

#[derive(Clone)]
struct Function {
    parameters: Vec<Expression>,
    name: String,
    condouts: Vec<Condout>,
    specification: Vec<Expression>,
    is_removable: bool
}

impl Function {
    fn _get_condouts(&self) -> Vec<Expression> {
        let mut vec: Vec<Expression> = vec![];

        for condout in &self.condouts {
            vec.push(Expression::Word(String::from("<COND>: ")));
            for cond in condout.cond.to_vec() {
                vec.push(cond)
            }

            vec.push(Expression::Word(String::from("<OUT>: ")));
            for out in condout.out.to_vec() {
                vec.push(out)
            }

            vec.push(Expression::Word(String::from("\n")));
        }

        vec
    }

    fn _printfn(&self) {
        println!();
        println!("fn Parameters: {}", format_stack(&self.parameters, DisplayType::Stack));
        println!("fn Name: {}", self.name);
        print!("fn Condouts:\n{}", format_stack(&self._get_condouts(), DisplayType::Stack));
        println!("fn Spec: {}", format_stack(&self.specification, DisplayType::Stack));
        println!();
    }
}

#[derive(Clone)]
struct Environment {
    stack: Vec<Expression>,
    functions: HashMap<String,Function>
}

#[derive(Clone)]
enum DisplayType {
    Stack,
    Print
}

fn _printlut(look_up_table: &HashMap<String,Expression>) {
    for (key, value) in look_up_table {
        let e = match value {
            Expression::Stack(stk) => Expression::List(stk.to_vec()),
            Expression::List(lst) => Expression::List(lst.to_vec()),
            Expression::Word(wrd) => Expression::Word(String::from(wrd)),
            Expression::Void => Expression::Word(String::from("void"))
        };
        let v: Vec<Expression> = vec![e];
        println!("Key: {}, Value: {}", key, format_stack(&v, DisplayType::Stack));
    }
}

fn not(b: bool) -> bool {
    !b
}

fn generate_environment(fns: HashMap<String,Function>) -> Environment {
    Environment {
        stack: vec![],
        functions: fns
    }
}

fn repeat_char(chr: char, n: u32) -> String {
    let mut line = String::from("");
    for _ in 0..n {
        line.push(chr);
    }

    line
}

fn read_user_input(leave_on_count: usize) -> String {
    std::io::stdout().flush().expect("Idk what happened here...");
    let mut content = String::new();
    
    let mut newline_count = 0;
    for line in io::stdin().lock().lines() {
        let unwrapped_line = line.unwrap();
        if unwrapped_line.len() == 0 {
            newline_count += 1;
        } else {
            newline_count = 0;
        }

        content.push_str(unwrapped_line.as_str());
        content.push(' '); //between the lines

        if newline_count == leave_on_count {
            break;
        }

        // content.push_str(unwrapped_line.as_str());
        // content.push(' '); //between the lines
    }

    content
}

fn get_input(n: usize) -> Vec<char> {
    let mut input_chars: Vec<char> = read_user_input(n).chars().collect();
    input_chars.reverse();
    input_chars
}

fn build_expression_list(input_chars: &mut Vec<char>, in_recursive_call: bool) -> Expression {
    let mut program: Vec<Expression> = vec![];
    let mut token = String::new();
    let mut program_is_list = false;

    while input_chars.len() > 0 {
        let c = input_chars.pop().unwrap();
        let last_c = match token.clone().chars().last() {
            Some(ch) => ch,
            _ => 'N'
        };

        if c.is_whitespace() {
            if token.len() > 0 {
                program.push(Expression::Word(String::from(&token)));
                token = String::new();
            }
        } else if c == '(' {
            if last_c == '\\' {
                token.push(c);
            } else {
                if token.len() > 0 {
                    program.push(Expression::Word(String::from(&token)));
                    token = String::new();
                }

                match build_expression_list(input_chars, true) {
                    Expression::Stack(stk) => {
                        program.push(Expression::Word(String::from("\\(")));
                        program.append(&mut stk.to_vec());
                    },
                    Expression::List(lst) => {
                        program.push(Expression::List(lst.to_vec()));
                    },
                    _ => panic!("While 'build_expr_list' returns Expression type, it should only return Stack or List variants.")
                }
            }
        } else if c == ')' {
            if last_c == '\\' {
                token.push(c);
            } else if in_recursive_call {
                if token.len() > 0 {
                    program.push(Expression::Word(String::from(&token)));
                    token = String::new();
                }

                program_is_list = true;
                break;
            } else {
                if token.len() > 0 {
                    program.push(Expression::Word(String::from(&token)));
                    token = String::new();
                }

                program.push(Expression::Word(String::from("\\)")))
            }
        } else {
            token.push(c);
        }
    }

    if token.len() > 0 {
        program.push(Expression::Word(String::from(&token)));
        //token = String::new();
    }

    if program_is_list {
        return Expression::List(program)
    } else {
        return Expression::Stack(program)   
    }
}

fn evaluate_list(env: &mut Environment, list: Vec<Expression>, rec_depth: usize) {
    let lst_env = generate_environment(env.functions.clone());
    let lst_env = evaluate_program(&lst_env, list, rec_depth + 1);
    env.stack.push(Expression::List(lst_env.stack));
}

//A function specification must have a parameter list, a function name,
// and a condout list. There for the specification must have
// more than three expressions
fn check_specification_length_of(function: Function) -> Option<Function> {
    if function.specification.len() > 2 {
        Some(function)
    } else {
        None
    }
}

fn ratify_implementation_error() -> String {
    String::from("Ratify implementation error!\n")
}

fn expected_word_or_list_not(this_expression: &str) -> String {
    ratify_implementation_error()
    + "\tExpected 'Word' or 'List', found '"
    + this_expression
    + "'."
}

fn check_for_parameter_list(function: Function) -> Option<Function> {
    //Parameters must come in a list
    match &function.specification[0] {
        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
        Expression::List(lst) => {
            Some(Function {
                parameters:     lst.to_vec(),
                name:           String::from("<>"),
                condouts:       vec![],
                specification:  function.specification,
                is_removable:   false
            })
        },
        Expression::Word(_) => return None,
        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
    }
}

fn flatten_and_insert(params: Vec<Expression>, nested: bool) -> Vec<String> {
    let mut flat_vec: Vec<String> = vec![];
    for expr in params {
        match &expr {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(vexpr) => {
                let mut sub_vec = flatten_and_insert(vexpr.to_vec(), true);
                flat_vec.append(&mut sub_vec);
            },
            Expression::Word(wrd) => {
                if nested {
                    flat_vec.push(String::from(wrd));
                    flat_vec.push(String::from("_") + wrd);
                } else {
                    flat_vec.push(String::from(wrd));
                }
            },
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
    }

    flat_vec
}

fn has_unique_elements<T>(iter: T) -> bool
where
    T:IntoIterator,
    T::Item :Eq + Hash,
{
    let mut uniq = HashSet::new();
    iter.into_iter().all(move |x| uniq.insert(x))
}

fn check_for_duplicate_parameter_names(function: Function) -> Option<Function> {
    let flat_param_list = flatten_and_insert(function.parameters.to_vec(), false);
    
    if has_unique_elements(flat_param_list) {
        Some(function)
    } else {
        None
    }
}

fn check_for_valid_function_name(function: Function) -> Option<Function> {
    //A valid function name must be a word
    match &function.specification[1] {
        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
        Expression::List(_) => return None,
        Expression::Word(wrd) => {
            Some(Function {
                parameters:     function.parameters,
                name:           String::from(wrd),
                condouts:       vec![],
                specification:  function.specification,
                is_removable:   false
            })
        },
        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
    }
}

fn generate_condout(param_len: usize, vex: Vec<Expression>) -> Option<Condout> {
    let mut condition: Vec<Expression> = vec![];
    let mut output: Vec<Expression> = vec![];
    
    let mut delimiter_found = false;

    for expr in vex {
        match &expr {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(_) => {
                if delimiter_found {
                    output.push(expr);
                } else {
                    condition.push(expr);
                }
            },
            Expression::Word(wrd) => {
                if delimiter_found {
                    output.push(expr);
                } else if wrd == "->" {
                    delimiter_found = true;
                    continue;
                } else {
                    condition.push(expr);
                }
            },
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
    }

    if delimiter_found {
        ()
    } else {
        output = condition;
        condition = vec![];
    }

    //A valid condition cannot have fewer expressions than there are parameters
    // if the condition is not empty
    let cond_len = condition.len();
    if cond_len > 0 && (cond_len != param_len) {
        return None
    } else {
        return 
        Some(Condout {
            cond: condition,
            out: output
        })
    }
}

fn check_for_valid_condouts(function: Function) -> Option<Function> {
    let mut cndouts: Vec<Condout> = vec![];

    let mut iterator = 0;
    for expr in &function.specification {
        if iterator > 1 {
            //A valid condout must be a list
            match &expr {
                Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
                Expression::List(lst) => {
                    match generate_condout(function.parameters.len(), lst.clone()) {
                        Some(condout) => cndouts.push(condout),
                        None => return None
                    }
                },
                Expression::Word(_) => return None,
                Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
            }
        }
        iterator += 1;
    }

    Some(Function{
        parameters:     function.parameters,
        name:           function.name,
        condouts:       cndouts,
        specification:  function.specification,
        is_removable:   false
    })
}

fn only_returns_function_name_of(function: &Function) -> bool {
    let condout = &function.condouts[0];
    if condout.cond.len() == 0 
    && condout.out.len() > 0 
    && condout.out.len() < 2 {
        match &condout.out[0] {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(_) => false,
            Expression::Word(wrd) => {
                if wrd == &function.name {
                    true
                } else {
                    false
                }
            },
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
    } else {
        false
    }
}

fn check_for_removability(function: Function) -> Option<Function> {
    let mut is_rem = false;

    //If there are zero input parameters, no conditions, and only
    //  one output that contains the function name, then the function
    //  is removable from the function dictionary
    if function.parameters.len() == 0
    && function.condouts.len() == 1
    && only_returns_function_name_of(&function) {
        is_rem = true;
    }

    Some(Function{
        parameters:     function.parameters,
        name:           function.name,
        condouts:       function.condouts,
        specification:  function.specification,
        is_removable:   is_rem
    })
}

//.and_then(fn) to pipeline
fn functionable(function: Function) -> Option<Function> {   
    check_specification_length_of(function)
    .and_then(check_for_parameter_list)
    .and_then(check_for_duplicate_parameter_names)
    .and_then(check_for_valid_function_name)
    .and_then(check_for_valid_condouts)
    .and_then(check_for_removability)
}

//                                              (isValid?, name, function)
fn generate_function(fn_spec: Vec<Expression>) -> (bool, String, Function) {
    let function = Function {
        parameters: vec![],
        name: String::from("<>"),
        condouts: vec![],
        specification: fn_spec,
        is_removable: false
    };
    let invalid_function = function.clone();

    //TODO: conversion to Result<Function,Err> //Clicked the morning of 2021-09-14
    let new_function: Option<Function> = functionable(function);
    match new_function {
        Some(valid_function) => {
            (
                true,
                valid_function.name.clone(),
                valid_function
            )
        },
        None => {
            (
                false,
                invalid_function.name.clone(),
                invalid_function
            )
        }
    }
}

fn provide_empty_lookup_results(param_list: Vec<Expression>, lut: &mut HashMap<String,Expression>) {
    for expr in param_list {
        match expr {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(lst) => provide_empty_lookup_results(lst, lut),
            Expression::Word(wrd) => {
                lut.insert(String::from(&wrd), Expression::Void);
                lut.insert(String::from("_") + &wrd.clone(), Expression::Void);
            },
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
    }
}

fn double_pairing(vals: Vec<Expression>, params: Vec<Expression>, lut: &mut HashMap<String,Expression>) {
    let vlen = vals.len();
    let plen = params.len();

    if vlen == 0 {
        provide_empty_lookup_results(params, lut)
    } else {
        //Iterate until we reach the aggregate parameter
        let mut iteration = 0;
        while iteration < plen-2 {
            if iteration < vlen {
                match &params[iteration] {
                    Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
                    Expression::List(param) => {
                        if vals.len() > 1 || vals.len() < 1 {
                            provide_empty_lookup_results(param.to_vec(), lut)
                        } else {
                            match &vals[0] {
                                Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
                                Expression::List(val) => {
                                    listed_pairing(val.to_vec(), param.to_vec(), lut)
                                },
                                Expression::Word(_) => {
                                    provide_empty_lookup_results(param.to_vec(), lut)
                                },
                                Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
                            }
                        }
                    },
                    Expression::Word(wrd) => {
                        lut.insert(String::from(wrd), Expression::Stack(vec![vals[iteration].clone()]));
                        if vlen > iteration + 1 {
                            lut.insert(String::from("_") + wrd, Expression::Stack(vec![vals[iteration].clone()]));
                        } else {
                            lut.insert(String::from("_") + wrd, Expression::Void);
                        }
                    },
                    Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
                }
            } else {
                provide_empty_lookup_results(vec![params[iteration].clone()], lut)
            }

            iteration += 1;
        }

        //Aggregate pairing
        match &params[plen-2] {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(param) => {
                if vlen > plen - 2 {
                    listed_pairing(vals[plen-2..vlen-1].to_vec(), vec![params[plen-2].clone()], lut);
                } else {
                    provide_empty_lookup_results(param.to_vec(), lut);
                }
            },
            Expression::Word(wrd) => {
                if vlen > plen - 2 {
                    lut.insert(String::from(wrd), Expression::Stack(vals[plen-2..vlen-1].to_vec()));
                } else {
                    lut.insert(String::from(wrd), Expression::Void);
                }
            },
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }

        //Last pairing
        match &params[plen-1] {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(param) => {
                // if vals.len() > 1 || vals.len() < 1 {
                //     provide_empty_lookup_results(param.to_vec(), lut)
                // } else {
                match &vals[vlen-1] {
                    Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
                    Expression::List(val) => {
                        listed_pairing(val.to_vec(), param.to_vec(), lut)
                    },
                    Expression::Word(_) => {
                        provide_empty_lookup_results(param.to_vec(), lut)
                    },
                    Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
                }
                //}
            },
            Expression::Word(wrd) => {
                lut.insert(String::from(wrd), Expression::Stack(vec![vals[vlen-1].clone()]));
                if vlen > plen - 2 {
                    lut.insert(String::from("_") + wrd, Expression::Stack(vec![vals[vlen-1].clone()]));
                } else {
                    lut.insert(String::from("_") + wrd, Expression::Void);
                }
            },
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
    }
}

fn listed_pairing(vals: Vec<Expression>, params: Vec<Expression>, lut: &mut HashMap<String,Expression>) {
    //println!("Params length: {}", params.len());
    if params.len() == 1 {
        match &params[0] {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(param) => {
                if vals.len() > 1 || vals.len() < 1 {
                    provide_empty_lookup_results(param.to_vec(), lut)
                } else {
                    match &vals[0] {
                        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
                        Expression::List(val) => {
                            listed_pairing(val.to_vec(), param.to_vec(), lut)
                        },
                        Expression::Word(_) => {
                            provide_empty_lookup_results(param.to_vec(), lut)
                        },
                        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
                    }
                }
            },
            Expression::Word(wrd) => {
                //println!("Assigned {} to {}!", format_stack(&vals), &wrd);
                lut.insert(String::from(wrd), Expression::Stack(vals));
            },
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
    } else if params.len() == 2 {
        if vals.len() > 0 {
            listed_pairing(vec![vals[0].clone()], vec![params[0].clone()], lut);
            if vals.len() > 1 {
                listed_pairing(vals[1..].to_vec(), vec![params[1].clone()], lut);
            } else {
                provide_empty_lookup_results(vec![params[1].clone()], lut);
            }
        } else {
            provide_empty_lookup_results(params, lut);
        }
    } else if params.len() > 2 {
        double_pairing(vals, params, lut);
    }
}

fn data_compare(val: Expression, param: Expression, lut: &mut HashMap<String,Expression>) {
    match param {
        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
        Expression::List(p_lst) => {
            match val {
                Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
                Expression::List(v_lst) => {
                    listed_pairing(v_lst, p_lst, lut)
                },
                Expression::Word(_)
                | Expression::Void => {
                    provide_empty_lookup_results(p_lst, lut)
                }
            }
        },
        Expression::Word(wrd) => {
            //The val may be Void. Dealt with when replacing reference
            lut.insert(wrd, val);
        },
        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
    }
}

//Need to fix underscore reference mod for non-list capture
fn build_lut(values: &Vec<Expression>, parameters: &Vec<Expression>, lut: &mut HashMap<String,Expression>) {
    let mut vals = values.clone();
    let mut params = parameters.clone();
    params.reverse();

    while params.len() > vals.len() {
        vals.push(Expression::Void);
    }

    while params.len() > 0 {
        data_compare(vals.pop().unwrap(), params.pop().unwrap(), lut);
    }
}

fn invalid_number_of_conditional_expressions(expected: usize, got: usize) -> String {
    ratify_implementation_error()
    + "\tInvalid number of conditional expressions.\n"
    + "\tExpected "
    + &expected.to_string()
    + ", got "
    + &got.to_string()
    + "."
}

fn replace_references(vec: Vec<Expression>, lut: &mut HashMap<String,Expression>) -> Vec<Expression> {
    let mut new_vec: Vec<Expression> = vec![];
    //println!("Ref: {}", format_stack(&vec));
    for expr in vec {
        match expr {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(c_lst) => {
                new_vec.push(Expression::List(replace_references(c_lst, lut)))
            },
            Expression::Word(wrd) => {
                if lut.contains_key(&wrd) {
                    let new_expr = lut.get(&wrd).unwrap().clone();
                    match new_expr {
                        Expression::Stack(lst) => {
                            // let temp_vec = replace_references(lst,lut);
                            // for exp in temp_vec {
                            //     new_vec.push(exp)
                            // }
                            //let temp_vec = replace_references(lst,lut);
                            for exp in lst {
                                new_vec.push(exp)
                            }
                        },
                        _ => new_vec.push(new_expr)
                    }
                    //Uncomment if commenting out the match
                    //new_vec.push(new_expr);
                } else {
                    new_vec.push(Expression::Word(String::from(wrd)));
                }
            },
            Expression::Void => new_vec.push(Expression::Void)
        }
    }

    new_vec
}

fn true_if_there_is_a_match(values: &Vec<Expression>, rec_flag: bool, cond_frame: Vec<Expression>, lut: &mut HashMap<String,Expression>) -> bool {
    if values.len() != cond_frame.len() && cond_frame.len() > 0 {
        panic!("\n\n{}\n\n", invalid_number_of_conditional_expressions(values.len(),cond_frame.len()));
    }
    
    let cond: Vec<Expression>;
    if rec_flag {
        cond = cond_frame;
    } else {
        //May find approximate use with reference modification?
        //cond = replace_references(cond_frame, lut);
        cond = cond_frame;
    }
    
    let mut there_be_a_match = true;
    let mut iterator = 0;
    // println!("Vals: {}", format_stack(&values));
    // println!("Cond: {}", format_stack(&cond));
    while iterator < cond.len() {
        let pair = (&values[iterator], &cond[iterator]);
        match pair {
            (Expression::Stack(_),_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            (Expression::List(v_lst), Expression::List(c_lst)) => {
                if v_lst.len() != c_lst.len() {
                    if v_lst.len() > 0 {
                        there_be_a_match = false;
                    } else {
                        for expr in c_lst {
                            match expr {
                                Expression::Void => continue,
                                _ => there_be_a_match = false
                            }
                        }
                    }
                } else {
                    there_be_a_match = true_if_there_is_a_match(v_lst, true, c_lst.to_vec(), lut);
                }
            },
            (Expression::Word(v_wrd), Expression::Word(c_word)) => {
                if v_wrd != c_word {
                    there_be_a_match = false;
                }
            },
            (Expression::Void, Expression::Void) => {
                if !rec_flag {
                    there_be_a_match = false;
                }
            },
            (_,_) => {
                there_be_a_match = false
            }
        }

        if !there_be_a_match {
            break;
        }

        iterator += 1;
    }

    return there_be_a_match
}

fn function_results(values: Vec<Expression>, function: Function, lut: &mut HashMap<String,Expression>) -> Vec<Expression> {
    let mut results: Vec<Expression> = vec![];

    let mut vals = values.clone();
    while vals.len() < function.parameters.len() {
        vals.push(Expression::Void);
    }
    vals.reverse();
    
    for condout in function.condouts {
        let conditions = replace_references(condout.cond, lut);
        let there_be_a_match = true_if_there_is_a_match(&vals, false, conditions, lut);
        if there_be_a_match {
            //These three lines enable anonymous recursion
            let mut new_fn_spec = function.specification.clone();
            new_fn_spec[1] = Expression::Word(String::from("->"));
            lut.insert(String::from("\\"), Expression::List(new_fn_spec));
            
            results = replace_references(condout.out, lut);
            break;
        }
    }

    results
}

//With better code, I would imagine this function is not needed
fn cleanup_vec(vec: Vec<Expression>) -> Vec<Expression> {
    let mut clean_vec: Vec<Expression> = vec![];

    for expr in vec {
        match expr {
            Expression::Stack(lst) => clean_vec.append(&mut cleanup_vec(lst)),
            Expression::List(lst) => clean_vec.push(Expression::List(cleanup_vec(lst))),
            Expression::Word(wrd) => clean_vec.push(Expression::Word(String::from(wrd))),
            Expression::Void => ()
        }
    }

    clean_vec
}

fn apply_fn(env: &mut Environment, function: Function) -> Vec<Expression> {
    let mut values: Vec<Expression> = vec![];
    let mut val_count = 0;
    //Push into "values" as many expressions that the function asks for AND are on the stack
    while env.stack.len() > 0 && val_count < function.parameters.len() {
        values.push(env.stack.pop().unwrap());
        val_count += 1;
    }

    let mut look_up_table: HashMap<String,Expression> = HashMap::new();
    build_lut(&values, &function.parameters, &mut look_up_table);
    //After building LUT, values may still be needed for reference modification
    //_printlut(&look_up_table);
    
    let output = cleanup_vec(function_results(values, function, &mut look_up_table));

    return output
}

fn stitch(list: Vec<Expression>, in_recursive_loop: bool) -> Expression {
    let mut new_list: Vec<Expression> =  vec![];
    let mut new_word = String::new();

    if not(in_recursive_loop) && list.len() == 0 {
        return Expression::List(list)
    }

    let mut it_can_be_stitched = true;
    for expr in list {
        match expr {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(lst) => {
                it_can_be_stitched = false;
                
                new_list.push(stitch(lst, true));
            },
            Expression::Word(wrd) => {
                new_list.push(Expression::Word(String::from(&wrd)));
                new_word.push_str(wrd.as_str());
            }
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
    }

    if it_can_be_stitched {
        return Expression::Word(new_word)
    } else {
        return Expression::List(new_list)
    }
}

fn ratify(env: &mut Environment) {
    let expr = env.stack.pop().unwrap();

    match &expr {
        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
        Expression::List(lst) => {
            if lst.len() > 0 {
                let mut sub_env = generate_environment(HashMap::new());
                sub_env = evaluate_program(&sub_env, lst.to_vec(), 0);
                env.stack.push(Expression::List(sub_env.stack));
            } else {
                env.stack.push(expr);
            }
        },
        Expression::Word(_) => {
            let msg = String::from("Ratify_expected_a_list_but_was_given_a_word");
            env.stack.push(
                Expression::List(
                    vec![
                        Expression::Word(msg)
                    ]
                )
            )
        },
        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
    }
}

fn input_or_print(env: &mut Environment) -> Vec<Expression> {
    let expr = env.stack.pop().unwrap();
    let mut new_program: Vec<Expression> = vec![];

    match &expr {
        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
        Expression::List(lst) => {
            if lst.len() > 0 {
                //Need to do an escape search for \n <newline>, \t <tab>, and \s <space>
                print!("{}", format_stack(lst, DisplayType::Print));
            } else {
                let input = match build_expression_list(&mut get_input(0),false) {
                    Expression::Stack(stk) => stk,
                    _ => panic!("While 'build_expr_list' returns Expression type, it should only return the Stack variant at the highest level.")
                };
                env.stack.push(Expression::List(input));
            }
        },
        Expression::Word(wrd) => {
            if wrd == "->" {
                //env.stack.push(expr)
                if env.stack.len() > 0 {
                    ratify(env);
                } else {
                    let msg = String::from("Ratify_was_not_provided_an_expression");
                    env.stack.push(
                        Expression::List(
                            vec![
                                Expression::Word(msg)
                            ]
                        )
                    )
                }
            } else {
                //push function spec and define
                let input = match build_expression_list(&mut get_input(0),false) {
                    Expression::Stack(stk) => stk,
                    _ => panic!("While 'build_expr_list' returns Expression type, it should only return the Stack variant at the highest level.")
                };
                let mut fn_spec: Vec<Expression> = vec![];
                fn_spec.push(Expression::List(vec![]));
                fn_spec.push(Expression::Word(String::from(wrd)));
                fn_spec.push(Expression::List(vec![
                    Expression::List(input)
                ]));
                new_program.push(Expression::List(fn_spec));
                new_program.push(Expression::Word(String::from("->")));
                new_program.push(Expression::Word(String::from("@")));
            }
        },
        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
    }

    new_program
}

fn rip(word: String) -> Expression {
    let mut new_list: Vec<Expression> = vec![];
    let word_chars: Vec<char> = word.chars().collect();

    for c in word_chars {
        new_list.push(Expression::Word(String::from(c)));
    }

    return Expression::List(new_list)
}

fn stitch_or_rip(env: &mut Environment) -> Vec<Expression> {
    let expr = env.stack.pop().unwrap();
    let mut new_program: Vec<Expression> = vec![];

    match &expr {
        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
        Expression::List(lst) => {
            new_program.push(stitch(lst.to_vec(), false));
        },
        Expression::Word(wrd) => {
            if wrd == "->" {
                //env.stack.push(expr)
                if env.stack.len() > 0 {
                    new_program = input_or_print(env);
                } else {
                    let msg = String::from("Input/Print_was_not_provided_an_expression");
                    env.stack.push(
                        Expression::List(
                            vec![
                                Expression::Word(msg)
                            ]
                        )
                    )
                }
            } else {
                new_program.push(rip(String::from(wrd)));
            }
        },
        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
    }

    return new_program
}

fn define(env: &mut Environment) -> Vec<Expression> {
    let expr = env.stack.pop().unwrap();
    let mut new_program: Vec<Expression> = vec![];

    match &expr {
        //Attempt to define
        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
        Expression::List(function_spec) => {
            let (function_spec_is_valid, function_name, function) = generate_function(function_spec.to_vec());
            //function._printfn();

            if function_spec_is_valid {
                if function_name == "->" {
                    //Run anonymous function
                    new_program = apply_fn(env, function);
                } else if function.is_removable && env.functions.contains_key(&function_name) {
                    //Remove function definition
                    env.functions.remove(&function_name);
                } else {
                    //Define function
                    env.functions.insert(function_name, function);
                }
            } else {
                //Maintain stack (indicating an invalid specification)
                //TODO: Return specific error result. I think this may require a fair bit of refactoring
                env.stack.push(
                    Expression::List(
                        vec![
                            Expression::Word(String::from("Invalid_Function_Spec:")),
                            expr
                        ]
                    )
                );
            }
        },
        //Attempt to get definition /OR/ Run language extension
        Expression::Word(wrd) => {
            if wrd == "->" {
                //Give the arrow back /OR/ Run arrow based language extension ;)
                //env.stack.push(expr)
                if env.stack.len() != 0 {
                    new_program = stitch_or_rip(env);
                } else {
                    let msg = String::from("Stitch/Rip_was_not_provided_an_expression");
                    env.stack.push(
                        Expression::List(
                            vec![
                                Expression::Word(msg)
                            ]
                        )
                    )
                }
            //} else if wrd == "_" {
            } else {
                //Push function specification to the stack if the word is a function, otherwise put word back
                match env.functions.get(wrd) {
                    Some(function) => env.stack.push(Expression::List(function.specification.to_vec())),
                    _ => env.stack.push(expr)
                }
            }
        }
        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
    }

    return new_program
}

fn call(env: &mut Environment, rec_depth: usize) -> Vec<Expression> {
    let expr = env.stack.pop().unwrap();
    let mut new_program: Vec<Expression> = vec![];

    match expr {
        Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
        Expression::List(lst) => evaluate_list(env, lst.to_vec(), rec_depth),
        Expression::Word(wrd) => {
            if wrd == "->" {
                if env.stack.len() != 0 {
                    new_program = define(env);
                }
            } else if env.functions.contains_key(&wrd) {// "_" check goes here for randomizing
                let function = env.functions.get(&wrd).unwrap().clone();
                new_program = apply_fn(env, function);
            } else {
                env.stack.push(Expression::Word(String::from(wrd)));
            }
        },
        Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
    }

    return new_program
}

fn evaluate_program(environment: &Environment, program: Vec<Expression>, rec_depth: usize) -> Environment {
    let mut temp_env = environment.clone();
    let mut expressions = program.clone();
    //Read right to left
    expressions.reverse();

    // if rec_depth > 10 {
    //     println!("Recursion depth exceeded");
    //     return temp_env
    // }

    let mut new_program: Vec<Expression> = vec![];
    while expressions.len() > 0 {
        let expr = expressions.pop().unwrap();

        match &expr {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List( _ ) => temp_env.stack.push(expr),
            Expression::Word(wrd) => {
                if wrd == "@" {
                    if temp_env.stack.len() == 0 {
                        continue;
                    } else {
                        new_program = call(&mut temp_env, rec_depth);
                    }
                } else {
                    temp_env.stack.push(expr);
                }
            },
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
        //println!("Debug: {}", format_stack(&temp_env.stack, DisplayType::Stack));

        while new_program.len() > 0 {
            expressions.push(new_program.pop().unwrap())
        }
    }

    temp_env
}

fn escape_mod(old_string: String) -> String {
    let mut new_string = String::new();

    let mut old_chars: Vec<char> = old_string.chars().collect();
    old_chars.reverse();

    let mut skip = false;
    let mut escape = false;
    let mut new_chars: Vec<char> = vec![];
    while old_chars.len() > 0 {
        let c = old_chars.pop().unwrap();
        // ((w) cls (w -> cls @)) -> @ (() print (-> -> -> -> @)) -> @ (()\k(())) print @
        match (skip, escape, c) {
            (_, false, '\\') => {
                skip = false;
                escape = true;
                new_chars.push(c);
            },
            (_, true, '\\') => {
                skip = false;
                escape = false;
            },
            (_, true, 's') => {
                escape = false;
                new_chars.pop();
                if new_chars.len() > 0 {
                    if new_chars[new_chars.len()-1] == ' ' {
                        new_chars.pop();
                    }
                }
                new_chars.push(' ');
            },
            (_, true, 'k') => {
                skip = true;
                escape = false;
                new_chars.pop();
                if new_chars.len() > 0 {
                    if new_chars[new_chars.len()-1] == ' ' {
                        new_chars.pop();
                    }
                }
            },
            (_, true, 'n') => {
                skip = false;
                escape = false;
                new_chars.pop();
                if new_chars.len() > 0 {
                    if new_chars[new_chars.len()-1] == ' ' {
                        new_chars.pop();
                    }
                }
                new_chars.push('\n');
            },
            (_, true, 't') => {
                skip = false;
                escape = false;
                new_chars.pop();
                if new_chars.len() > 0 {
                    if new_chars[new_chars.len()-1] == ' ' {
                        new_chars.pop();
                    }
                }
                new_chars.push('\t');
            }
            (true, _, ' ') => {
                skip = false;
                escape = false;
            }
            // (_, true, '(') => {
            //     skip = false;
            //     escape = false;
            //     new_chars.pop();
            //     new_chars.push('(');
            // },
            // (_, true, ')') => {
            //     skip = false;
            //     escape = false;
            //     new_chars.pop();
            //     new_chars.push(')');
            // },
            (_,true,_) => {
                skip = false;
                escape = false;
                if c != ' ' {
                    new_chars.push(' ');
                }
                new_chars.push(c);
            },
            (_, _, _) => {
                skip = false;
                escape = false;
                new_chars.push(c);
            }
        }
    }

    new_chars.reverse();
    while new_chars.len() > 0 {
        new_string.push(new_chars.pop().unwrap());
    }

    new_string
}

fn format_stack(stack: &Vec<Expression>, format: DisplayType) -> String {
    let mut stout = String::new();
    
    for expr in stack {
        match expr {
            Expression::Stack(_) => panic!("\n\n{}\n\n", expected_word_or_list_not("Stack")),
            Expression::List(vexpr) => {
                if stout.len() > 0 {
                    stout = stout + " (" + &format_stack(vexpr, format.clone()) + ")";
                } else {
                    stout = stout + "(" + &format_stack(vexpr, format.clone()) + ")";
                }
            },
            Expression::Word(wrd) => {
                if stout.len() > 0 {
                    stout = stout + " " + &wrd;
                } else {
                    stout = stout + &wrd;
                }
            }
            Expression::Void => panic!("\n\n{}\n\n", expected_word_or_list_not("Void"))
        }
    }
    
    match format {
        DisplayType::Print => {
            stout = escape_mod(stout.clone());
        }
        _ => ()
    }

    stout
}

fn repl() {
    let mut main_environment = generate_environment(HashMap::new());
    loop {
        println!("-------<<<INPUT>>>-------{}Write code, then press 'Enter' three times", repeat_char(' ', 15));
        
        let program = match build_expression_list(&mut get_input(2),false) {
            Expression::Stack(stk) => stk,
            _ => panic!("While 'build_expr_list' returns Expression type, it should only return the Stack variant at the highest level.")
        };
        
        //println!("{}", format_stack(&program));
        println!("-------<<<CONSOLE>>>-------");
        main_environment = evaluate_program(&main_environment, program, 0);
        println!("\n\n\n");
        println!("-------<<<STACK>>>-------");
        println!("{}", format_stack(&main_environment.stack, DisplayType::Stack));
        println!("\n\n\n");
    }
}

fn main() {
    repl();
}