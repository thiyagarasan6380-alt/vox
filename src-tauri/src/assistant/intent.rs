//! Understands simple English commands without AI. Other wording goes to `ai`.
use crate::security::permissions::Action;

/// What was asked about a file or folder, before any name has been looked up.
#[derive(Debug, PartialEq)]
pub enum FileRequest {
    CreateFolder { name: String, place: Option<String> },
    Find(String),
    Open { name: String, folder: bool },
    Delete { name: String, folder: bool },
    Rename { name: String, to: String },
    Move { name: String, place: String },
}

/// The words of a command without politeness: lower-cased, and with their capitals.
fn normalize(text: &str) -> (Vec<String>, Vec<String>) {
    let text = text.replace(" dot ", ".");
    let original: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| ",.!?\"'".contains(c)))
        .filter(|w| !w.is_empty())
        .collect();
    let lower: Vec<String> = original.iter().map(|w| w.to_lowercase()).collect();
    let mut words: Vec<&str> = lower.iter().map(String::as_str).collect();

    let mut skipped = 0;
    for lead in [
        &["hey", "ultron"][..],
        &["ok", "ultron"],
        &["ultron"],
        &["hey", "neo"],
        &["ok", "neo"],
        &["neo"],
        &["hey", "vox"],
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
    let end = skipped + words.len();
    (
        words.iter().map(|w| w.to_string()).collect(),
        original[skipped..end]
            .iter()
            .map(|w| w.to_string())
            .collect(),
    )
}

/// Only a greeting or the assistant's name. Answered at once, without any model.
pub fn is_greeting(text: &str) -> bool {
    let (words, _) = normalize(text);
    words
        .iter()
        .all(|w| ["hey", "hi", "hello", "neo", "ok", "okay"].contains(&w.as_str()))
}

/// What to look up and summarise, as opposed to "search for", which opens the browser.
pub fn parse_lookup(text: &str) -> Option<String> {
    const LEADS: [&[&str]; 14] = [
        &["look", "up"],
        &["research"],
        &["find", "out", "about"],
        &["find", "information", "about"],
        &["find", "information", "on"],
        &["search", "the", "web", "for"],
        &["search", "the", "internet", "for"],
        &["search", "online", "for"],
        &["what's", "the", "latest", "on"],
        &["what's", "the", "latest", "about"],
        &["what", "is", "the", "latest", "on"],
        &["latest", "news", "about"],
        &["latest", "news", "on"],
        &["news", "about"],
    ];
    let (lower, spoken) = normalize(text);
    let words: Vec<&str> = lower.iter().map(String::as_str).collect();
    let rest = |from: usize| (spoken.len() > from).then(|| spoken[from..].join(" "));
    if let Some(lead) = LEADS.iter().find(|lead| words.starts_with(lead)) {
        return rest(lead.len());
    }
    // "What's the latest Ubuntu version" and "who won ...": only current facts will do.
    match words.as_slice() {
        ["what's" | "whats", "the", "latest", ..] => rest(3).map(|q| format!("latest {q}")),
        ["what", "is", "the", "latest", ..] => rest(4).map(|q| format!("latest {q}")),
        ["who", "won", _, ..] => rest(0),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
pub enum CodeRequest {
    Write(String),
    Run,
}

pub fn parse_code(text: &str) -> Option<CodeRequest> {
    let (lower, _) = normalize(text);
    let words: Vec<&str> = lower.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["run" | "execute", "it" | "that" | "code"]
        | ["run" | "execute", "the" | "that" | "this", "code" | "program" | "script"] => {
            Some(CodeRequest::Run)
        }
        ["write" | "create" | "generate" | "make" | "give" | "show", rest @ ..]
            if rest
                .iter()
                .take(6)
                .any(|w| ["code", "program", "script", "function", "python"].contains(w)) =>
        {
            Some(CodeRequest::Write(text.trim().to_string()))
        }
        _ => None,
    }
}

/// File commands always say "file", "folder" or "document", except rename and move.
pub fn parse_file(text: &str) -> Option<FileRequest> {
    let (lower, spoken) = normalize(text);
    let mut words: Vec<&str> = lower.iter().map(String::as_str).collect();
    // Articles carry no meaning here; remember where each kept word came from.
    let kept: Vec<usize> = (0..words.len())
        .filter(|&i| !["a", "an", "the", "my"].contains(&words[i]))
        .collect();
    words = kept.iter().map(|&i| words[i]).collect();
    let join = |from: usize, to: usize| -> Option<String> {
        (from < to).then(|| {
            kept[from..to]
                .iter()
                .map(|&i| spoken[i].as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
    };
    let end = words.len();
    // Where the name starts after an optional "called" or "named".
    let name_from = |n: usize| match words.get(n) {
        Some(&("called" | "named")) => n + 1,
        _ => n,
    };
    let is_folder = |w: &str| w == "folder";
    const KINDS: [&str; 3] = ["file", "folder", "document"];

    match words.as_slice() {
        ["create" | "make", rest @ ..] => {
            let skip = usize::from(rest.first() == Some(&"new"));
            if rest.get(skip) != Some(&"folder") {
                return None;
            }
            let start = name_from(skip + 2);
            let (stop, place) = match words.as_slice() {
                [.., "in", place] => (end - 2, Some(place.to_string())),
                _ => (end, None),
            };
            Some(FileRequest::CreateFolder {
                name: join(start, stop)?,
                place,
            })
        }
        ["find", kind, ..] if KINDS.contains(kind) || *kind == "files" => {
            Some(FileRequest::Find(join(name_from(2), end)?))
        }
        ["open", kind, ..] if KINDS.contains(kind) => Some(FileRequest::Open {
            name: join(name_from(2), end)?,
            folder: is_folder(kind),
        }),
        ["delete" | "remove", kind, ..] if KINDS.contains(kind) => Some(FileRequest::Delete {
            name: join(name_from(2), end)?,
            folder: is_folder(kind),
        }),
        ["rename", ..] => {
            let start = if KINDS.contains(words.get(1)?) { 2 } else { 1 };
            let to = words.iter().position(|w| *w == "to")?;
            Some(FileRequest::Rename {
                name: join(name_from(start), to)?,
                to: join(to + 1, end)?,
            })
        }
        ["move", .., "to", place] => {
            let start = if KINDS.contains(words.get(1)?) { 2 } else { 1 };
            Some(FileRequest::Move {
                name: join(name_from(start), end - 2)?,
                place: place.to_string(),
            })
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SystemPart {
    Cpu,
    Memory,
    Storage,
    MemoryAndStorage,
    All,
}

/// Questions about this computer's load. Every word must be expected, so that general
/// questions such as "what is RAM" stay conversation.
pub fn parse_system(text: &str) -> Option<SystemPart> {
    const FILLER: &str = "how much many what what's is are my the of am i we using used use free \
        left available do does have check show me tell current currently usage status space \
        and on this right now there doing health please";
    const SYSTEM: [&str; 3] = ["system", "computer", "laptop"];
    let (words, _) = normalize(text);
    let (mut cpu, mut memory, mut storage, mut system, mut cue) =
        (false, false, false, false, false);
    for word in &words {
        match word.as_str() {
            "cpu" | "processor" => cpu = true,
            "ram" | "memory" => memory = true,
            "storage" | "disk" => storage = true,
            w if SYSTEM.contains(&w) => system = true,
            w if FILLER.split_whitespace().any(|f| f == w) => {
                cue |= [
                    "much",
                    "using",
                    "used",
                    "free",
                    "left",
                    "available",
                    "check",
                    "show",
                    "usage",
                    "status",
                    "doing",
                    "health",
                ]
                .contains(&w);
            }
            _ => return None,
        }
    }
    if !cue {
        return None;
    }
    match (cpu, memory, storage) {
        (true, false, false) => Some(SystemPart::Cpu),
        (false, true, false) => Some(SystemPart::Memory),
        (false, false, true) => Some(SystemPart::Storage),
        (false, true, true) => Some(SystemPart::MemoryAndStorage),
        (false, false, false) => system.then_some(SystemPart::All),
        _ => Some(SystemPart::All),
    }
}

/// "Explain this error": the only request that reads the clipboard. As above, every word
/// must be expected, so that talk about errors in general stays conversation.
pub fn asks_to_explain(text: &str) -> bool {
    const EXPECTED: &str = "explain this that the my error errors message terminal what what's \
        does do mean is wrong with fix solve how i can you help me copied it clipboard read in";
    let (words, _) = normalize(text);
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    has(&["error", "errors"])
        && has(&["explain", "fix", "solve", "mean", "wrong", "help", "read"])
        && words
            .iter()
            .all(|w| EXPECTED.split_whitespace().any(|e| e == w))
}

#[derive(Debug, PartialEq)]
pub enum NoteRequest {
    Save(String),
    Recall,
    ForgetLast,
}

/// Notes are saved only on these explicit words, never guessed from conversation.
pub fn parse_note(text: &str) -> Option<NoteRequest> {
    let (words, spoken) = normalize(text);
    let said = words.join(" ");
    match said.as_str() {
        "what do you remember"
        | "what do you remember about me"
        | "what am i working on"
        | "what are my projects"
        | "what have i learned"
        | "show my notes"
        | "read my notes" => return Some(NoteRequest::Recall),
        "forget that" | "forget the last note" | "delete the last note" => {
            return Some(NoteRequest::ForgetLast)
        }
        _ => {}
    }
    let lead = [
        "remember that",
        "remember",
        "make a note that",
        "make a note",
        "take a note that",
        "take a note",
        "note that",
    ]
    .iter()
    .find(|lead| said.starts_with(&format!("{lead} ")))?;
    let rest = spoken[lead.split(' ').count()..].join(" ");
    Some(NoteRequest::Save(rest))
}

/// Requests Ubuntu does not allow, so the user gets a reason instead of "unknown command".
pub fn unsupported(text: &str) -> Option<&'static str> {
    let (words, _) = normalize(text);
    let about_windows = words
        .last()
        .is_some_and(|w| w == "window" || w == "windows")
        && [
            "minimize", "minimise", "maximize", "maximise", "close", "switch",
        ]
        .contains(&words[0].as_str());
    about_windows.then_some("Neo cannot control other apps' windows. Ubuntu's Wayland blocks it.")
}

/// Returns `None` when the words are not one of the known commands.
/// "Go to YouTube and search for ..." and "search for ... on YouTube".
fn on_a_site(words: &[&str], spoken: &[String]) -> Option<Action> {
    let prefix = |site: &str| match site {
        "youtube" => Some(YOUTUBE),
        "google" => Some(GOOGLE),
        _ => None,
    };
    if let ["search", .., "on" | "in", site] = words {
        let from = if words.get(1) == Some(&"for") { 2 } else { 1 };
        let query = spoken.get(from..words.len() - 2)?.join(" ");
        return (!query.is_empty()).then(|| prefix(site).map(|p| search(p, &query)))?;
    }
    // Speech recognition often hears "go to" as "welcome to".
    let lead = match words {
        ["go" | "welcome" | "get", "to", ..] => 2,
        ["open", ..] => 1,
        _ => return None,
    };
    let site = words.get(lead)?;
    let prefix = prefix(site)?;
    let mut at = lead + 1;
    if words.get(at) == Some(&"and") {
        at += 1;
    }
    if words.get(at) == Some(&"search") {
        at += 1;
        if words.get(at) == Some(&"for") {
            at += 1;
        }
        let query = spoken.get(at..)?.join(" ");
        return (!query.is_empty()).then(|| search(prefix, &query));
    }
    (words.len() == lead + 1 && lead == 2)
        .then(|| Action::OpenUrl(format!("https://www.{site}.com")))
}

pub fn parse(text: &str) -> Option<Action> {
    let (lower, spoken) = normalize(text);
    let words: Vec<&str> = lower.iter().map(String::as_str).collect();
    let after = |n: usize| (spoken.len() > n).then(|| spoken[n..].join(" "));

    if let Some(up) = loudness(&words) {
        return Some(Action::ChangeVolume { up });
    }

    if let Some(action) = on_a_site(&words, &spoken) {
        return Some(action);
    }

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
        ["screenshot"]
        | ["take", "screenshot"]
        | ["take", "a", "screenshot"]
        | ["take", "a", "screen", "shot"]
        | ["capture", "screen"]
        | ["capture", "the" | "my", "screen"] => Some(Action::TakeScreenshot),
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

/// "It's too loud" asks for less volume, which a small model can get backwards.
fn loudness(words: &[&str]) -> Option<bool> {
    let said = words.join(" ");
    let rest = [
        "it's ",
        "it’s ",
        "its ",
        "it is ",
        "the volume is ",
        "the sound is ",
    ]
    .iter()
    .find_map(|lead| said.strip_prefix(lead))
    .unwrap_or(&said);
    match rest {
        "too loud" => Some(false),
        "too quiet" | "too low" | "too soft" => Some(true),
        _ => None,
    }
}

/// A plain "search for ..." right after opening YouTube means search YouTube. Saying
/// "Google" still searches Google.
pub fn follow_up(action: Action, text: &str, on_youtube: bool) -> Action {
    match action {
        Action::OpenUrl(url) if on_youtube && !text.to_lowercase().contains("google") => {
            Action::OpenUrl(match url.strip_prefix(GOOGLE) {
                Some(query) => format!("{YOUTUBE}{query}"),
                None => url,
            })
        }
        other => other,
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
    fn recognises_code_requests() {
        assert_eq!(parse_code("Neo, run it."), Some(CodeRequest::Run));
        assert_eq!(parse_code("execute the script"), Some(CodeRequest::Run));
        let write = "Write a Python program that lists primes";
        assert_eq!(parse_code(write), Some(CodeRequest::Write(write.into())));
        let java = "give the java code to print hello world";
        assert_eq!(parse_code(java), Some(CodeRequest::Write(java.into())));
        assert_eq!(parse_code("show me my files"), None);
        assert_eq!(parse_code("create a folder called reports"), None);
        assert_eq!(parse_code("run firefox"), None);
    }

    #[test]
    fn searches_on_a_named_site_and_looks_up_current_facts() {
        let youtube = Some(search(YOUTUBE, "Java tutorial"));
        for text in [
            "Welcome to YouTube, and search for Java tutorial.",
            "go to YouTube and search Java tutorial",
            "open youtube and search for Java tutorial",
            "search for Java tutorial on YouTube",
        ] {
            assert_eq!(parse(text), youtube, "{text}");
        }
        assert_eq!(
            parse("go to youtube"),
            Some(Action::OpenUrl("https://www.youtube.com".into()))
        );
        assert_eq!(
            parse_lookup("What's the latest Ubuntu version?"),
            Some("latest Ubuntu version".into())
        );
    }

    #[test]
    fn tells_looking_up_from_opening_a_search() {
        assert_eq!(
            parse_lookup("Neo, look up Rust ownership."),
            Some("Rust ownership".into())
        );
        assert_eq!(
            parse_lookup("search the web for Ubuntu 26.04"),
            Some("Ubuntu 26.04".into())
        );
        assert_eq!(parse_lookup("search for cats"), None);
        assert_eq!(parse_lookup("look up"), None);
    }

    #[test]
    fn a_greeting_is_not_a_command() {
        for text in ["Hey", "Hello Neo.", "Hey Neo", "neo"] {
            assert!(is_greeting(text), "{text}");
        }
        assert!(!is_greeting("hey open Firefox"));
        assert!(!is_greeting("something fishy"));
    }

    #[test]
    fn understands_common_commands() {
        let app = |n: &str| Some(Action::OpenApp(n.into()));
        let url = |u: &str| Some(Action::OpenUrl(u.into()));
        assert_eq!(parse("Open Firefox."), app("firefox"));
        assert_eq!(
            parse("Hey Neo, can you open the Calculator for me please?"),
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
        for text in ["It's too loud.", "Too loud", "The volume is too loud"] {
            assert_eq!(
                parse(text),
                Some(Action::ChangeVolume { up: false }),
                "{text}"
            );
        }
        assert_eq!(
            parse("It is too quiet"),
            Some(Action::ChangeVolume { up: true })
        );
        assert_eq!(parse("the movie was too loud"), None);
        assert_eq!(parse("Lock my computer"), Some(Action::LockScreen));
    }

    #[test]
    fn understands_file_commands() {
        let s = String::from;
        assert_eq!(
            parse_file("Create a new folder called My Projects."),
            Some(FileRequest::CreateFolder {
                name: s("Projects"),
                place: None
            }),
            "articles such as \"my\" are dropped"
        );
        assert_eq!(
            parse_file("Make folder Photos in Downloads"),
            Some(FileRequest::CreateFolder {
                name: s("Photos"),
                place: Some(s("downloads"))
            })
        );
        assert_eq!(
            parse_file("Find the file report."),
            Some(FileRequest::Find(s("report")))
        );
        assert_eq!(
            parse_file("Open file notes dot txt"),
            Some(FileRequest::Open {
                name: s("notes.txt"),
                folder: false
            })
        );
        assert_eq!(
            parse_file("Delete the folder old"),
            Some(FileRequest::Delete {
                name: s("old"),
                folder: true
            })
        );
        assert_eq!(
            parse_file("Rename file notes to ideas"),
            Some(FileRequest::Rename {
                name: s("notes"),
                to: s("ideas")
            })
        );
        assert_eq!(
            parse_file("Move report to Downloads"),
            Some(FileRequest::Move {
                name: s("report"),
                place: s("downloads")
            })
        );
        for other in [
            "open files",
            "open firefox",
            "delete everything",
            "create a folder",
        ] {
            assert_eq!(parse_file(other), None, "{other}");
        }
    }

    #[test]
    fn understands_screenshots_and_explains_window_limits() {
        for text in ["Take a screenshot.", "Screenshot", "Capture the screen"] {
            assert_eq!(parse(text), Some(Action::TakeScreenshot), "{text}");
        }
        assert_eq!(parse("I took a screenshot"), None);
        assert!(unsupported("Minimize the window.").is_some());
        assert!(unsupported("Close this window").is_some());
        assert!(unsupported("open firefox").is_none() && unsupported("").is_none());
    }

    #[test]
    fn a_search_after_youtube_stays_on_youtube() {
        let next = |text: &str, on| follow_up(parse(text).unwrap(), text, on);
        let youtube = parse("search youtube for Java tutorial").unwrap();
        assert_eq!(next("Search Java tutorial", true), youtube);
        assert_ne!(next("Search Java tutorial", false), youtube);
        assert_ne!(next("Google Java tutorial", true), youtube);
        assert_eq!(
            next("open github.com", true),
            parse("open github.com").unwrap()
        );
    }

    #[test]
    fn understands_questions_about_the_computer() {
        use SystemPart::*;
        for (text, part) in [
            ("How much RAM and storage am I using?", MemoryAndStorage),
            ("Neo, what's my CPU usage?", Cpu),
            ("How much memory is free?", Memory),
            ("Check disk space", Storage),
            ("How is my computer doing?", All),
            ("System status.", All),
        ] {
            assert_eq!(parse_system(text), Some(part), "{text}");
        }
        for chat in [
            "What is RAM?",
            "How much RAM should I buy?",
            "Open the disk usage analyzer",
            "How are you doing?",
            "",
        ] {
            assert_eq!(parse_system(chat), None, "{chat}");
        }
    }

    #[test]
    fn reads_the_clipboard_only_when_asked_about_an_error() {
        for yes in [
            "Explain this error.",
            "Neo, what does this error mean?",
            "Help me fix the terminal error",
        ] {
            assert!(asks_to_explain(yes), "{yes}");
        }
        for no in [
            "What is an error?",
            "Explain error handling in Rust",
            "Explain this",
            "",
        ] {
            assert!(!asks_to_explain(no), "{no}");
        }
    }

    #[test]
    fn saves_notes_only_on_explicit_words() {
        use NoteRequest::*;
        assert_eq!(
            parse_note("Neo, remember that I am learning Rust ownership."),
            Some(Save("I am learning Rust ownership".into()))
        );
        assert_eq!(
            parse_note("Make a note the project is VOX"),
            Some(Save("the project is VOX".into()))
        );
        assert_eq!(parse_note("What am I working on?"), Some(Recall));
        assert_eq!(parse_note("Forget that."), Some(ForgetLast));
        for no in [
            "remember",
            "do you remember my name",
            "I remember that day",
            "",
        ] {
            assert_eq!(parse_note(no), None, "{no}");
        }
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
