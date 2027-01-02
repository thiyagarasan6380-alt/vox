//! Writes a small Python program on request and keeps the latest one, so "run it" can offer
//! it for confirmation. Writing never runs anything.
use super::{chat, explain, Setup};
use std::sync::{Mutex, PoisonError};

const INSTRUCTIONS: &str = "Write a short Python 3 program for the request, using only the \
standard library. It runs with no internet, no access to the user's files and no keyboard \
input, so never call input(); use example values and print the result. Reply with one fenced \
code block and nothing else.";

static LAST: Mutex<Option<String>> = Mutex::new(None);

pub fn last() -> Option<String> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn forget() {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The program inside the first fenced block, or the whole answer if there is no fence.
fn extract(answer: &str) -> Option<String> {
    let answer = answer.replace('\r', "");
    let code = match answer.split_once("```") {
        // The rest of the opening line names the language.
        Some((_, rest)) => rest.split_once('\n')?.1.split("```").next()?,
        None => &answer,
    };
    let code = code.trim_end().trim_start_matches('\n');
    (!code.is_empty()).then(|| code.to_string())
}

pub async fn write(setup: &Setup, request: &str, sent_online: &mut bool) -> Result<String, String> {
    forget();
    let answer = chat::ask(
        setup,
        [INSTRUCTIONS, INSTRUCTIONS],
        &[],
        &explain::redact(request),
        700,
        sent_online,
    )
    .await?;
    let code = extract(&answer).ok_or("The model did not write any code. Please try again.")?;
    // Rather refuse than show a program with its end cut off.
    crate::security::permissions::program(&code)?;
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(code.clone());
    Ok(format!(
        "Here is the program, Sir. Read it, then say \"run it\" if you want it run.\n\n\
         ```\n{code}\n```"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_program_out_of_the_answer() {
        let answer = "Sure:\r\n```python\r\nfor i in range(2):\r\n    print(i)\r\n```\r\nDone.";
        assert_eq!(
            extract(answer).as_deref(),
            Some("for i in range(2):\n    print(i)")
        );
        assert_eq!(extract("print(1)\n").as_deref(), Some("print(1)"));
        assert_eq!(extract("```python\n```"), None);
    }
}
