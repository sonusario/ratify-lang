use crate::{environment::*, error::*, expr::*};
use std::io::{self, BufRead};

pub fn read(
    envs: &mut Vec<Environment>,
) -> Result<(Vec<Vec<Expr>>, &mut Vec<Environment>), RatifyError> {
    println!(
        "-------<<<Input>>>-------{}Write code, then press 'Enter' three times",
        " ".repeat(15)
    );

    get_user_input(envs).and_then(parse)
}

// Parsable expressions include: words, strings, numbers, and lists
pub fn parse(
    (input, envs): (String, &mut Vec<Environment>),
) -> Result<(Vec<Vec<Expr>>, &mut Vec<Environment>), RatifyError> {
    let mut tokens = input.chars().peekable();
    let mut buffer = String::new();
    let mut depth = 0;
    let mut escaped = false;
    let mut in_string = false;
    let mut nested_lists: Vec<Vec<Expr>> = vec![Vec::new()];

    while let Some(ch) = tokens.next() {
        if escaped {
            buffer.push(ch);
            escaped = false;
        } else {
            match ch {
                '\\' => escaped = true,
                '{' if !in_string => {
                    in_string = true;
                    push_buffer_to_nested_list(&mut buffer, &mut nested_lists, &depth);
                }
                '}' if in_string => {
                    in_string = false;
                    nested_lists[depth].push(Expr::String(buffer.clone()));
                    buffer.clear();
                }
                '(' => {
                    push_buffer_to_nested_list(&mut buffer, &mut nested_lists, &depth);
                    depth += 1;
                    nested_lists.push(Vec::new());
                }
                ')' => {
                    if depth == 0 {
                        return Err(RatifyError::UnexpectedParen);
                    }
                    push_buffer_to_nested_list(&mut buffer, &mut nested_lists, &depth);
                    depth -= 1;
                    let nested_list = nested_lists.pop().unwrap();

                    nested_lists[depth].push(Expr::List(nested_list));
                }
                ch if ch.is_whitespace() && !in_string => {
                    push_buffer_to_nested_list(&mut buffer, &mut nested_lists, &depth);
                }
                _ => buffer.push(ch),
            }
        }
    }

    if in_string || depth != 0 {
        return Err(RatifyError::UnexpectedEOF((
            depth,
            if in_string { '}' } else { ')' },
        )));
    }

    push_buffer_to_nested_list(&mut buffer, &mut nested_lists, &depth);

    Ok((nested_lists, envs))
}

fn push_buffer_to_nested_list(
    buffer: &mut String,
    nested_lists: &mut Vec<Vec<Expr>>,
    depth: &usize,
) {
    if !buffer.is_empty() {
        nested_lists[*depth].push(match buffer.parse::<i32>() {
            Ok(num) => Expr::Number(num),
            Err(_) => Expr::Word(buffer.clone()),
        });
        buffer.clear();
    }
}

fn get_user_input(
    envs: &mut Vec<Environment>,
) -> Result<(String, &mut Vec<Environment>), RatifyError> {
    let mut content: String = String::new();

    let mut newline_count: usize = 0;
    for line in io::stdin().lock().lines() {
        let unwrapped_line: String = line.expect("Error reading from STDIN");

        if unwrapped_line.is_empty() {
            newline_count += 1;
        } else {
            newline_count = 0;
        }

        content += &unwrapped_line;
        content.push('\n');

        if newline_count == 2 {
            break;
        }
    }

    Ok((content, envs))
}
