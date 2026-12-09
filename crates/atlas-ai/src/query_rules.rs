//! Deterministic plain-English to filter-DSL translation.
//!
//! Covers the common, well-structured phrasings: sizes ("bigger than 1gb",
//! "large"), ages ("from last year", "older than 6 months", "old"), file
//! types ("pdfs", "zip"), categories ("videos", "photos", "installers") and
//! well-known folders ("in downloads").
//!
//! Why this exists next to an LLM (see ADR 0013): measured against the local
//! models this app actually runs on, the model path was unreliable on exactly
//! these everyday requests. `llama3.2` (3B) answered "large pdf files from
//! last year" with `type:pdf size>1y in:"last year"` (an invalid size, so the
//! whole answer was rejected and the search fell back to matching all six
//! words literally, finding nothing), and "old installers" with `type:exe
//! size>1gb` (valid, but an invented size filter that hides almost every
//! installer). `llama3.2:1b` answered "videos bigger than 1gb" with
//! `type:video` (a category name, never a real extension). A small rule set
//! gets all of these right, instantly, and identically every time; the model
//! is still used for anything the rules do not recognize.
//!
//! The output is only ever a DSL string, re-parsed by `atlas_search::parser`
//! like any other query, so this module adds no new execution surface.

use atlas_search::parser::parse;

/// Translate `input` with the built-in rules, or `None` if they found no
/// filterable structure at all (the caller then asks the model).
#[must_use]
pub fn translate_with_rules(input: &str) -> Option<String> {
    // Someone typing the DSL itself into the plain-English box gets it back
    // untouched rather than "translated" a second time.
    if let Ok(query) = parse(input.trim()) {
        if !query.filters.is_empty() {
            return Some(input.trim().to_string());
        }
    }

    let tokens = tokenize(input);
    let negated = tokens.iter().any(|t| NEGATIONS.contains(&t.as_str()));
    let mut state = State::default();
    let mut i = 0;
    while i < tokens.len() {
        i += state.consume(&tokens, i, negated);
    }
    state.finish()
}

const NEGATIONS: &[&str] = &[
    "not",
    "haven't",
    "havent",
    "hasn't",
    "hasnt",
    "didn't",
    "didnt",
    "never",
    "unopened",
    "untouched",
    "unused",
    "without",
];

const STOPWORDS: &[&str] = &[
    "a",
    "about",
    "all",
    "an",
    "and",
    "any",
    "are",
    "at",
    "be",
    "by",
    "can",
    "did",
    "do",
    "every",
    "file",
    "files",
    "find",
    "for",
    "from",
    "get",
    "give",
    "have",
    "i",
    "in",
    "is",
    "it",
    "items",
    "just",
    "like",
    "list",
    "made",
    "me",
    "modified",
    "my",
    "of",
    "on",
    "ones",
    "only",
    "or",
    "please",
    "saved",
    "show",
    "some",
    "stuff",
    "than",
    "that",
    "the",
    "them",
    "there",
    "these",
    "things",
    "this",
    "those",
    "to",
    "touched",
    "used",
    "was",
    "were",
    "what",
    "where",
    "which",
    "with",
    "you",
    "opened",
    "created",
    "downloaded",
    "edited",
    "changed",
    "since",
    "added",
    "taken",
    "got",
    "received",
];

const EXTENSIONS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "csv", "rtf", "odt", "jpg", "jpeg",
    "png", "gif", "webp", "bmp", "heic", "svg", "tiff", "mp4", "mov", "mkv", "avi", "webm", "wmv",
    "m4v", "mp3", "wav", "flac", "aac", "ogg", "m4a", "zip", "rar", "7z", "tar", "gz", "iso",
    "exe", "msi", "dmg", "pkg", "deb", "rpm", "py", "rs", "js", "java", "cpp", "json", "html",
    "css", "sql", "epub",
];

const FOLDERS: &[&str] = &[
    "downloads",
    "desktop",
    "documents",
    "pictures",
    "music",
    "videos",
    "onedrive",
];

#[derive(Default)]
struct State {
    extension: Option<String>,
    kind: Option<&'static str>,
    size: Option<String>,
    size_adjective: Option<&'static str>,
    age: Option<String>,
    age_adjective: Option<&'static str>,
    folder: Option<String>,
    text: Vec<String>,
}

impl State {
    /// Consume one or more tokens starting at `i`; returns how many.
    fn consume(&mut self, tokens: &[String], i: usize, negated: bool) -> usize {
        let word = tokens[i].as_str();
        let next = tokens.get(i + 1).map(String::as_str);

        // "bigger than 1gb", "older than 6 months", "in the last 3 days", ...
        if let Some((cmp, used)) = comparator(tokens, i) {
            if let Some((quantity, q_used)) = quantity(tokens, i + used) {
                self.apply_comparison(cmp, &quantity, negated);
                let trailing_old = tokens
                    .get(i + used + q_used)
                    .is_some_and(|t| t == "old" || t == "ago");
                return used + q_used + usize::from(trailing_old);
            }
        }

        // "in downloads", "from my desktop", "in the reports folder"
        if word == "in" || word == "from" || word == "under" {
            if let Some((folder, used)) = folder_after(tokens, i + 1) {
                self.folder = Some(folder);
                return 1 + used;
            }
        }

        // "this/last/past week|month|year"
        if matches!(word, "this" | "last" | "past") {
            if let Some(period) = next.and_then(period_age) {
                self.set_relative_age(period, negated);
                return 2;
            }
        }
        match word {
            "today" => {
                self.set_relative_age("1d", negated);
                return 1;
            }
            "yesterday" => {
                self.set_relative_age("2d", negated);
                return 1;
            }
            "recent" | "recently" | "new" | "newest" | "latest" => {
                self.age_adjective.get_or_insert("age<30d");
                return 1;
            }
            "old" | "older" | "oldest" | "stale" | "ancient" | "forgotten" => {
                self.age_adjective.get_or_insert("age>1y");
                return 1;
            }
            "large" | "big" | "bigger" | "larger" | "heavy" => {
                self.size_adjective.get_or_insert("size>10mb");
                return 1;
            }
            "huge" | "massive" | "giant" | "enormous" | "biggest" | "largest" => {
                self.size_adjective = Some("size>1gb");
                return 1;
            }
            "small" | "tiny" | "little" | "smallest" => {
                self.size_adjective.get_or_insert("size<1mb");
                return 1;
            }
            _ => {}
        }

        if let Some(ext) = extension_word(word) {
            self.extension.get_or_insert(ext);
            return 1;
        }
        if let Some((kind, keep_word)) = kind_word(word) {
            self.kind.get_or_insert(kind);
            if let Some(text) = keep_word {
                self.text.push(text.to_string());
            }
            return 1;
        }

        if !STOPWORDS.contains(&word) && !NEGATIONS.contains(&word) && !is_number(word) {
            self.text.push(singular(word));
        }
        1
    }

    fn apply_comparison(&mut self, cmp: Cmp, quantity: &Quantity, negated: bool) {
        match quantity.unit {
            Unit::Size(unit) => {
                let op = cmp.op();
                self.size = Some(format!("size{op}{}{unit}", quantity.value));
            }
            Unit::Age(unit) => {
                // "older than", "more than N old" -> older (age>); "within",
                // "in the last", "less than N old" -> newer (age<).
                let older = matches!(cmp, Cmp::Gt | Cmp::Ge) != negated;
                let op = if older { ">" } else { "<" };
                self.age = Some(format!("age{op}{}{unit}", quantity.value));
            }
        }
    }

    fn set_relative_age(&mut self, period: &str, negated: bool) {
        // "from last year" means modified within the last year; "haven't
        // opened in a year" (negated) means the opposite.
        let op = if negated { ">" } else { "<" };
        self.age = Some(format!("age{op}{period}"));
    }

    fn finish(self) -> Option<String> {
        let mut filters: Vec<String> = Vec::new();
        if let Some(ext) = self.extension {
            filters.push(format!("type:{ext}"));
        } else if let Some(kind) = self.kind {
            // Folders are stored with size 0, so "large folders" cannot be
            // answered by a folder filter plus a size filter; keep the size.
            let has_size = self.size.is_some() || self.size_adjective.is_some();
            if !(kind == "folder" && has_size) {
                filters.push(format!("kind:{kind}"));
            }
        }
        if let Some(size) = self.size {
            filters.push(size);
        } else if let Some(adjective) = self.size_adjective {
            filters.push(adjective.to_string());
        }
        if let Some(age) = self.age {
            filters.push(age);
        } else if let Some(adjective) = self.age_adjective {
            filters.push(adjective.to_string());
        }
        if let Some(folder) = self.folder {
            filters.push(format!("in:{folder}"));
        }
        if filters.is_empty() {
            return None;
        }
        let mut parts = self.text;
        parts.extend(filters);
        let query = parts.join(" ");
        // Never hand back anything the real parser would reject.
        parse(&query).ok().map(|_| query)
    }
}

#[derive(Clone, Copy)]
enum Cmp {
    Gt,
    Ge,
    Lt,
    Le,
}

impl Cmp {
    const fn op(self) -> &'static str {
        match self {
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Lt => "<",
            Self::Le => "<=",
        }
    }
}

/// A comparison phrase starting at `i`, and how many tokens it spans.
fn comparator(tokens: &[String], i: usize) -> Option<(Cmp, usize)> {
    let w = |k: usize| tokens.get(i + k).map_or("", String::as_str);
    match (w(0), w(1), w(2)) {
        ("in" | "during" | "from" | "over", "the", "last" | "past") => Some((Cmp::Lt, 3)),
        ("bigger" | "larger" | "greater" | "more" | "older" | "heavier", "than", _) => {
            Some((Cmp::Gt, 2))
        }
        ("smaller" | "less" | "fewer" | "newer" | "younger" | "lighter", "than", _) => {
            Some((Cmp::Lt, 2))
        }
        ("at", "least", _) => Some((Cmp::Ge, 2)),
        ("at", "most", _) => Some((Cmp::Le, 2)),
        ("over" | "above" | "exceeding" | ">", _, _) => Some((Cmp::Gt, 1)),
        (">=", _, _) => Some((Cmp::Ge, 1)),
        ("<=", _, _) => Some((Cmp::Le, 1)),
        // "in" / "for" ("opened in a year", "for 6 months") only count when a
        // quantity follows: "in downloads" falls through to the folder rule.
        ("under" | "below" | "within" | "last" | "past" | "<" | "in" | "for", _, _) => {
            Some((Cmp::Lt, 1))
        }
        _ => None,
    }
}

enum Unit {
    Size(&'static str),
    Age(&'static str),
}

struct Quantity {
    value: String,
    unit: Unit,
}

/// A number plus unit starting at `i` ("10mb", "10 mb", "2.5 gigabytes",
/// "6 months", "a year"), and how many tokens it spans.
fn quantity(tokens: &[String], i: usize) -> Option<(Quantity, usize)> {
    let first = tokens.get(i)?;
    let value_of = |s: &str| -> Option<String> {
        match s {
            "a" | "an" | "one" => Some("1".to_string()),
            "two" => Some("2".to_string()),
            "three" => Some("3".to_string()),
            "six" => Some("6".to_string()),
            _ if is_number(s) => Some(s.to_string()),
            _ => None,
        }
    };
    // Glued: "10mb", "2.5gb", "3y".
    let split = first
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(first.len());
    if split > 0 && split < first.len() {
        let (number, unit) = first.split_at(split);
        if let Some(unit) = unit_word(unit, true) {
            return Some((
                Quantity {
                    value: number.to_string(),
                    unit,
                },
                1,
            ));
        }
    }
    // Separate: "10 mb", "a year", "6 months".
    let value = value_of(first)?;
    let unit = unit_word(tokens.get(i + 1)?, false)?;
    Some((Quantity { value, unit }, 2))
}

/// `compact` allows the one-letter forms that are only unambiguous glued to
/// a number ("3y", "2w"); `m` alone is never accepted (month or megabyte?).
fn unit_word(word: &str, compact: bool) -> Option<Unit> {
    Some(match word {
        "b" | "byte" | "bytes" => Unit::Size("b"),
        "kb" | "kib" | "kilobyte" | "kilobytes" => Unit::Size("kb"),
        "mb" | "mib" | "megabyte" | "megabytes" | "meg" | "megs" => Unit::Size("mb"),
        "gb" | "gib" | "gigabyte" | "gigabytes" | "gig" | "gigs" => Unit::Size("gb"),
        "tb" | "tib" | "terabyte" | "terabytes" => Unit::Size("tb"),
        "day" | "days" => Unit::Age("d"),
        "week" | "weeks" | "wk" | "wks" => Unit::Age("w"),
        "month" | "months" | "mo" | "mos" => Unit::Age("m"),
        "year" | "years" | "yr" | "yrs" => Unit::Age("y"),
        "d" if compact => Unit::Age("d"),
        "w" if compact => Unit::Age("w"),
        "y" if compact => Unit::Age("y"),
        _ => return None,
    })
}

fn period_age(word: &str) -> Option<&'static str> {
    match word {
        "day" | "24h" => Some("1d"),
        "week" => Some("7d"),
        "month" => Some("30d"),
        "year" => Some("1y"),
        _ => None,
    }
}

/// A well-known folder name after "in"/"from"/"under", optionally preceded
/// by "my"/"the" ("in my downloads"), or "<name> folder" ("in the reports
/// folder"). Returns the folder substring and tokens consumed.
fn folder_after(tokens: &[String], i: usize) -> Option<(String, usize)> {
    let mut j = i;
    while tokens
        .get(j)
        .is_some_and(|t| t == "my" || t == "the" || t == "a")
    {
        j += 1;
    }
    let name = tokens.get(j)?;
    if FOLDERS.contains(&name.as_str()) {
        let trailing_folder = tokens.get(j + 1).is_some_and(|t| t == "folder");
        return Some((name.clone(), j + 1 - i + usize::from(trailing_folder)));
    }
    if tokens.get(j + 1).is_some_and(|t| t == "folder") && !STOPWORDS.contains(&name.as_str()) {
        return Some((name.clone(), j + 2 - i));
    }
    None
}

fn extension_word(word: &str) -> Option<String> {
    match word {
        "spreadsheet" | "spreadsheets" | "excel" => return Some("xlsx".to_string()),
        "presentation" | "presentations" | "slides" | "powerpoint" => {
            return Some("pptx".to_string())
        }
        _ => {}
    }
    let bare = word.trim_start_matches('.');
    let singular = bare.strip_suffix('s').unwrap_or(bare);
    [bare, singular]
        .into_iter()
        .find(|w| EXTENSIONS.contains(w))
        .map(str::to_string)
}

/// A category word, plus an optional free-text word to keep alongside it
/// ("screenshots" means images *named* like screenshots).
fn kind_word(word: &str) -> Option<(&'static str, Option<&'static str>)> {
    Some(match word {
        "image" | "images" | "photo" | "photos" | "picture" | "pictures" | "pic" | "pics"
        | "wallpaper" | "wallpapers" => ("image", None),
        "screenshot" | "screenshots" => ("image", Some("screenshot")),
        "video" | "videos" | "movie" | "movies" | "clip" | "clips" | "recording" | "recordings"
        | "film" | "films" => ("video", None),
        "audio" | "music" | "song" | "songs" | "track" | "tracks" | "podcast" | "podcasts" => {
            ("audio", None)
        }
        "document" | "documents" | "docs" | "paper" | "papers" => ("document", None),
        "archive" | "archives" | "compressed" | "zipped" => ("archive", None),
        "installer" | "installers" | "setup" | "setups" => ("installer", None),
        "code" | "source" | "script" | "scripts" => ("code", None),
        "folder" | "folders" | "directory" | "directories" => ("folder", None),
        _ => return None,
    })
}

fn is_number(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|c| c.is_ascii_digit() || c == '.')
        && word.chars().any(|c| c.is_ascii_digit())
}

/// Naive singular form for free text, so "invoices" still prefix-matches a
/// file named "invoice_2025.pdf" (FTS matches token *prefixes*).
fn singular(word: &str) -> String {
    if word.len() > 3 && word.ends_with('s') && !word.ends_with("ss") {
        word[..word.len() - 1].to_string()
    } else {
        word.to_string()
    }
}

/// Lowercase words, splitting off comparison symbols and dropping
/// punctuation that is never meaningful here.
fn tokenize(input: &str) -> Vec<String> {
    let spaced: String = input
        .to_lowercase()
        .chars()
        .flat_map(|c| match c {
            '>' | '<' | '=' => vec![' ', c, ' '],
            ',' | ';' | '?' | '!' | '(' | ')' | '"' | '[' | ']' => vec![' '],
            _ => vec![c],
        })
        .collect();
    let mut tokens: Vec<String> = Vec::new();
    for raw in spaced.split_whitespace() {
        let word = raw.trim_end_matches(['.', ':']).to_string();
        // Re-join ">" "=" into ">=" / "<=".
        if word == "=" {
            if let Some(last) = tokens.last_mut() {
                if last == ">" || last == "<" {
                    last.push('=');
                    continue;
                }
            }
        }
        if !word.is_empty() {
            tokens.push(word);
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(input: &str) -> Option<String> {
        translate_with_rules(input)
    }

    #[test]
    fn the_requests_the_local_models_got_wrong() {
        assert_eq!(
            t("large pdf files from last year").as_deref(),
            Some("type:pdf size>10mb age<1y")
        );
        assert_eq!(
            t("old installers").as_deref(),
            Some("kind:installer age>1y")
        );
        assert_eq!(
            t("videos bigger than 1gb").as_deref(),
            Some("kind:video size>1gb")
        );
        assert_eq!(
            t("screenshots from last week").as_deref(),
            Some("screenshot kind:image age<7d")
        );
    }

    #[test]
    fn sizes_with_words_glued_units_and_symbols() {
        assert_eq!(t("files over 100 megabytes").as_deref(), Some("size>100mb"));
        assert_eq!(
            t("zip files smaller than 2.5gb").as_deref(),
            Some("type:zip size<2.5gb")
        );
        assert_eq!(t("photos > 5 mb").as_deref(), Some("kind:image size>5mb"));
        assert_eq!(
            t("at least 1 gb of video").as_deref(),
            Some("kind:video size>=1gb")
        );
        assert_eq!(t("huge files").as_deref(), Some("size>1gb"));
        assert_eq!(t("tiny images").as_deref(), Some("kind:image size<1mb"));
    }

    #[test]
    fn ages_relative_and_explicit() {
        assert_eq!(
            t("documents older than 6 months").as_deref(),
            Some("kind:document age>6m")
        );
        assert_eq!(
            t("music added in the last 3 days").as_deref(),
            Some("kind:audio age<3d")
        );
        assert_eq!(
            t("pdfs from this month").as_deref(),
            Some("type:pdf age<30d")
        );
        assert_eq!(
            t("recent spreadsheets").as_deref(),
            Some("type:xlsx age<30d")
        );
        assert_eq!(t("files more than 2 years old").as_deref(), Some("age>2y"));
    }

    #[test]
    fn negation_flips_a_relative_age() {
        assert_eq!(
            t("pdfs I haven't opened in a year").as_deref(),
            Some("type:pdf age>1y"),
            "\"haven't opened in a year\" means older than a year"
        );
    }

    #[test]
    fn folders_and_free_text() {
        assert_eq!(
            t("photos from my desktop").as_deref(),
            Some("kind:image in:desktop")
        );
        assert_eq!(
            t("tax documents in downloads").as_deref(),
            Some("tax kind:document in:downloads")
        );
        assert_eq!(
            t("invoices in the taxes folder").as_deref(),
            Some("invoice in:taxes")
        );
    }

    #[test]
    fn large_folders_keep_the_size_not_a_useless_folder_filter() {
        // Folder rows have size 0, so kind:folder plus a size never matches.
        assert_eq!(t("folders larger than 20 mb").as_deref(), Some("size>20mb"));
    }

    #[test]
    fn nothing_structured_means_ask_the_model() {
        assert_eq!(t("invoices"), None);
        assert_eq!(t("that thing about the wedding"), None);
        assert_eq!(t(""), None);
    }

    #[test]
    fn the_dsl_itself_passes_through_untouched() {
        assert_eq!(
            t("type:pdf size>10mb").as_deref(),
            Some("type:pdf size>10mb")
        );
    }

    #[test]
    fn every_rule_output_parses() {
        for input in [
            "large pdf files from last year",
            "videos bigger than 1gb",
            "old installers",
            "music added in the last 3 days",
            "photos from my desktop",
            "zip files smaller than 2.5gb",
        ] {
            let out = t(input).expect("structured");
            assert!(parse(&out).is_ok(), "{input} -> {out} must parse");
        }
    }
}
