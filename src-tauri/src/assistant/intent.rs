//! Understands simple English commands without AI. Step 10 adds free-form language.
use crate::security::permissions::Action;

/// Returns `None` when the words are not one of the known commands.
pub fn parse(text: &str) -> Option<Action> {
    let original: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| ",.!?\"'".contains(c)))
        .filter(|w| !w.is_empty())
        .collect();
    let lower: Vec<String> = original.iter().map(|w| w.to_lowercase()).collect();
    let mut words: Vec<&str> = lower.iter().map(String::as_str).collect();

    // Drop politeness around the command.
    let mut skipped = 0;
    for lead in [
        &["hey", "vox"][..],
        &["vox"],
        &["can", "you"],
        &["could", "you"],
        &["please"],
    ] {
        if words[skipped..].starts_with(lead) {
            skipped += lead.len();
        }
    }
    words.drain(..skipped);
    loop {
        match words.as_slice() {
            [.., "for", "me"] => words.truncate(words.len() - 2),
            [.., "please"] => words.truncate(words.len() - 1),
            _ => break,
        }
    }
    // The same words with their capitals, for search terms.
    let spoken = &original[skipped..skipped + words.len()];
    let after = |n: usize| (spoken.len() > n).then(|| spoken[n..].join(" "));

    match words.as_slice() {
        ["mute"] | ["mute", "volume" | "sound"] | ["mute", "the", "volume" | "sound"] => {
            Some(Action::Mute(true))
        }
        ["unmute"] | ["unmute", "volume" | "sound"] | ["unmute", "the", "volume" | "sound"] => {
            Some(Action::Mute(false))
        }
        ["lock", "computer" | "screen" | "laptop" | "pc"]
        | ["lock", "the" | "my", "computer" | "screen" | "laptop" | "pc"] => {
            Some(Action::LockScreen)
        }
        ["volume" | "increase" | "raise" | "decrease" | "lower" | "reduce" | "turn", ..]
            if words.len() <= 4 && words.contains(&"volume") =>
        {
            let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
            match (
                has(&["up", "increase", "raise"]),
                has(&["down", "decrease", "lower", "reduce"]),
            ) {
                (true, false) => Some(Action::ChangeVolume { up: true }),
                (false, true) => Some(Action::ChangeVolume { up: false }),
                _ => None,
            }
        }
        ["search", "youtube", "for", ..] => after(3).map(|q| search(YOUTUBE, &q)),
        ["search", "google", "for", ..] => after(3).map(|q| search(GOOGLE, &q)),
        ["search", "for", ..] => after(2).map(|q| search(GOOGLE, &q)),
        ["search" | "google", ..] => after(1).map(|q| search(GOOGLE, &q)),
        ["open" | "launch" | "start", rest @ ..] => {
            let name = match rest {
                ["the" | "my", tail @ ..] => tail,
                _ => rest,
            };
            match name {
                [] => None,
                [site] if is_domain(site) => Some(Action::OpenUrl(format!("https://{site}"))),
                _ => Some(Action::OpenApp(name.join(" "))),
            }
        }
        _ => None,
    }
}

const GOOGLE: &str = "https://www.google.com/search?q=";
const YOUTUBE: &str = "https://www.youtube.com/results?search_query=";

fn search(prefix: &str, query: &str) -> Action {
    let encoded: String = query
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    Action::OpenUrl(format!("{prefix}{encoded}"))
}

fn is_domain(word: &str) -> bool {
    [".com", ".org", ".net", ".in", ".io", ".dev"]
        .iter()
        .any(|end| word.len() > end.len() && word.ends_with(end))
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_common_commands() {
        let app = |n: &str| Some(Action::OpenApp(n.into()));
        let url = |u: &str| Some(Action::OpenUrl(u.into()));
        assert_eq!(parse("Open Firefox."), app("firefox"));
        assert_eq!(
            parse("Hey VOX, can you open the Calculator for me please?"),
            app("calculator")
        );
        assert_eq!(
            parse("Launch Visual Studio Code"),
            app("visual studio code")
        );
        assert_eq!(parse("Open github.com."), url("https://github.com"));
        assert_eq!(
            parse("Please search for Java tutorials & tips."),
            url("https://www.google.com/search?q=Java%20tutorials%20%26%20tips")
        );
        assert_eq!(
            parse("Search YouTube for Rust"),
            url("https://www.youtube.com/results?search_query=Rust")
        );
        for up in [
            "Volume up.",
            "Increase the volume",
            "Turn the volume up, please.",
        ] {
            assert_eq!(parse(up), Some(Action::ChangeVolume { up: true }), "{up}");
        }
        assert_eq!(
            parse("turn down the volume"),
            Some(Action::ChangeVolume { up: false })
        );
        assert_eq!(parse("Mute."), Some(Action::Mute(true)));
        assert_eq!(parse("Lock my computer"), Some(Action::LockScreen));
    }

    #[test]
    fn ignores_ordinary_speech() {
        for text in [
            "",
            "Hello, welcome to the world.",
            "open",
            "do not turn up the volume",
            "I want to lock the computer later",
            "delete everything",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
