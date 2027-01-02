//! Writes a small Python program on request and keeps the latest one, so "run it" can offer
//! it for confirmation. Writing never runs anything.
use super::{chat, explain, Setup};
use std::sync::{Mutex, PoisonError};

const INSTRUCTIONS: &str = "Write a short program for the request. Use Python 3 with only the \
standard library, unless another language is named. A Python program runs with no internet, no access to the user's files and no keyboard \
input, so never call input(); use example values and print the result. Reply with one fenced code \
block, marked with its language, and nothing else.";

static LAST: Mutex<Option<String>> = Mutex::new(None);

pub fn last() -> Option<String> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn forget() {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The program inside the first fenced block, or the whole answer if there is no fence.
fn extract(answer: &str) -> Option<(String, String)> {
    let answer = answer.replace('\r', "");
    let (language, code) = match answer.split_once("```") {
        // The rest of the opening line names the language.
        Some((_, rest)) => {
            let (language, body) = rest.split_once('\n')?;
            (language, body.split("```").next()?)
        }
        None => ("", answer.as_str()),
    };
    let code = code.trim_end().trim_start_matches('\n');
    (!code.is_empty()).then(|| (language.trim().to_lowercase(), code.to_string()))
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
    let (language, code) =
        extract(&answer).ok_or("The model did not write any code. Please try again.")?;
    // Rather refuse than show a program with its end cut off.
    crate::security::permissions::program(&code)?;
    let next = if ["", "python", "python3", "py"].contains(&language.as_str()) {
        *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(code.clone());
        "Read it, then say \"run it\" if you want it run."
    } else {
        "I can show it, but I can only run Python."
    };
    Ok(format!(
        "Here is the program, Sir. {next}\n\n```{language}\n{code}\n```"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_program_out_of_the_answer() {
        let answer = "Sure:\r\n```python\r\nfor i in range(2):\r\n    print(i)\r\n```\r\nDone.";
        let found = |language: &str, code: &str| Some((language.into(), code.into()));
        assert_eq!(
            extract(answer),
            found("python", "for i in range(2):\n    print(i)")
        );
        assert_eq!(extract("print(1)\n"), found("", "print(1)"));
        assert_eq!(extract("```python\n```"), None);
    }
}
