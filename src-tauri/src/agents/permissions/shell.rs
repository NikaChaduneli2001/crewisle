//! Reads a shell command into the simple commands it is made of, without running anything.

use std::{collections::HashMap, env, path::Path};

/// Words that come before a command without being one.
const KEYWORDS: [&str; 12] = ["if", "then", "elif", "else", "while", "until", "do", "!", "{", "}", "fi", "done"];
/// Programs that run the command that follows them.
const WRAPPERS: [&str; 8] = ["command", "nohup", "env", "time", "nice", "exec", "timeout", "xargs"];
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "eval", "ssh"];
const DECLARES: [&str; 5] = ["export", "local", "declare", "typeset", "readonly"];
const MAX_DEPTH: usize = 6;
/// How many values, and how many variables, one word is followed through.
const MAX_VALUES: usize = 100;

#[derive(Debug, Default, Clone)]
pub struct Word {
    /// Without its quotes.
    pub text: String,
    /// The shell looks for files with names like it.
    pub pattern: bool,
    /// A variable or another command fills in a part, and nobody knows with what.
    pub expands: bool,
    /// What a variable fills in is taken apart at its spaces, as without quotes.
    pub splits: bool,
}

impl Word {
    /// It stands for exactly this text.
    pub fn is_literal(&self) -> bool {
        !self.pattern && !self.expands
    }

    pub fn program(&self) -> &str {
        Path::new(&self.text).file_name().and_then(|name| name.to_str()).unwrap_or(&self.text)
    }

    pub fn starts_with_variable(&self, name: &str) -> bool {
        let rest = self.text.strip_prefix('$').unwrap_or_default();
        let rest = rest.strip_prefix(name).or_else(|| rest.strip_prefix(&format!("{{{name}}}")));
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

/// One program with its arguments.
#[derive(Debug, Default)]
pub struct Simple {
    pub words: Vec<Word>,
    /// The files it empties to write what it prints into them, as with `>`.
    pub writes: Vec<Word>,
    /// Those it adds that to, as with `>>`.
    pub adds: Vec<Word>,
    /// Text that is fed to it with `<<`.
    input: String,
    /// It gets more arguments from what another program prints.
    pub fed: bool,
    /// It is inside of another command or in parentheses, so changing the folder does not last.
    pub nested: bool,
    /// It runs on another computer.
    pub remote: bool,
}

impl Simple {
    fn is_empty(&self) -> bool {
        self.words.is_empty() && self.writes.is_empty() && self.adds.is_empty()
    }

    pub fn program(&self) -> &str {
        self.words.first().map_or("", Word::program)
    }

    pub fn text(&self) -> String {
        let words: Vec<_> = self.words.iter().map(|word| word.text.as_str()).collect();
        format!("{}\n{}", words.join(" "), self.input)
    }
}

/// The simple commands in the order they are written, also those inside of others. `None` if
/// the text is not a complete command.
pub fn read(command: &str) -> Option<Vec<Simple>> {
    let mut variables = Variables::default();
    // Where it is then, whatever it has changed its folder to.
    variables.learn("PWD", Word { text: ".".into(), ..Default::default() });
    if let Some(home) = env::home_dir() {
        variables.learn("HOME", Word { text: home.to_string_lossy().into_owned(), ..Default::default() });
    }
    read_nested(command, 0, variables)
}

/// What the variables of a command can be, as far as it says so itself. One that is set more than
/// once can be any of it. Without values, only the running command knows.
#[derive(Default, Clone)]
struct Variables(HashMap<String, Vec<Word>>);

impl Variables {
    fn learn(&mut self, name: &str, value: Word) {
        // Once another command has filled it, it has no values any more.
        let is_filled = value.text.contains('`');
        match self.0.get_mut(name) {
            Some(values) if is_filled => values.clear(),
            Some(values) if values.is_empty() => {}
            Some(values) => values.push(value),
            None => drop(self.0.insert(name.to_owned(), if is_filled { Vec::new() } else { vec![value] })),
        }
    }

    /// Fills in what is known in a command, and learns what it sets.
    fn follow(&mut self, simple: &mut Simple) {
        for words in [&mut simple.words, &mut simple.writes, &mut simple.adds] {
            *words = words.drain(..).flat_map(|word| self.fill(word)).collect();
        }
        let mut words = simple.words.iter().skip_while(|word| KEYWORDS.contains(&word.text.as_str())).peekable();
        let first = words.peek().map_or("", |word| word.text.as_str());
        if first == "for" {
            let name = words.nth(1).map_or("", |word| word.text.as_str());
            for value in words.skip(1) {
                self.learn(name, value.clone());
            }
            return;
        }
        let declares = DECLARES.contains(&first);
        for word in words.skip(usize::from(declares)) {
            if let Some((name, value)) = assignment(&word.text) {
                self.learn(name, Word { text: value.to_owned(), ..word.clone() });
            } else if let Some((name, _)) = word.text.split_once("+=") {
                self.0.insert(name.to_owned(), Vec::new());
            } else if !declares {
                break;
            }
        }
    }

    fn fill(&self, word: Word) -> Vec<Word> {
        if !word.expands || word.text.matches('$').count() > MAX_VALUES {
            return vec![word];
        }
        let mut filled = Vec::new();
        self.fill_from(&word, 0, &mut filled);
        if filled.len() >= MAX_VALUES {
            return vec![word];
        }
        filled
    }

    fn fill_from(&self, word: &Word, from: usize, filled: &mut Vec<Word>) {
        if filled.len() >= MAX_VALUES {
            return;
        }
        let known = |(at, _): (usize, &str)| {
            let (name, end) = variable(&word.text, at)?;
            Some((at, end, self.0.get(name).filter(|values| !values.is_empty())?))
        };
        let Some((start, end, values)) = word.text[from..].match_indices('$').map(|(at, it)| (from + at, it)).find_map(known) else {
            let expands = word.text.contains(['$', '`']);
            let whole = Word { expands, ..word.clone() };
            if word.splits && assignment(&word.text).is_none() {
                filled.extend(word.text.split_whitespace().map(|part| Word { text: part.to_owned(), ..whole.clone() }));
            } else {
                filled.push(whole);
            }
            return;
        };
        for value in values {
            let text = format!("{}{}{}", &word.text[..start], value.text, &word.text[end..]);
            let pattern = word.pattern || value.pattern || (word.splits && value.text.contains(['*', '?', '[']));
            self.fill_from(&Word { text, pattern, ..word.clone() }, start + value.text.len(), filled);
        }
    }
}

/// The name in `$name` or `${name}` at `at`, and where it ends.
fn variable(text: &str, at: usize) -> Option<(&str, usize)> {
    let rest = &text[at + 1..];
    let (rest, brace) = rest.strip_prefix('{').map_or((rest, 0), |rest| (rest, 1));
    let length = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
    let is_whole = length > 0 && (brace == 0 || rest[length..].starts_with('}'));
    is_whole.then(|| (&rest[..length], at + 1 + length + 2 * brace))
}

/// The two sides of `name=value`.
fn assignment(text: &str) -> Option<(&str, &str)> {
    let is_name = |name: &str| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    text.split_once('=').filter(|(name, _)| is_name(name))
}

fn read_nested(command: &str, depth: usize, mut variables: Variables) -> Option<Vec<Simple>> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut reader = Reader { rest: command.chars().collect(), at: 0, found: Vec::new(), inner: Vec::new(), groups: 0 };
    reader.run()?;
    let mut all = Vec::new();
    for mut simple in reader.found {
        variables.follow(&mut simple);
        let simple = unwrap(simple);
        if SHELLS.contains(&simple.program()) {
            // What a shell is given to run, as text or as its input.
            let words = simple.words.iter().skip(1).map(|word| &word.text).filter(|text| text.contains(' '));
            for text in words.chain([&simple.input]) {
                let remote = simple.program() == "ssh";
                let nested = read_nested(text, depth + 1, variables.clone())?;
                all.extend(nested.into_iter().map(|it| Simple { remote: remote || it.remote, ..it }));
            }
        }
        all.push(simple);
    }
    for inner in reader.inner {
        all.extend(read_nested(&inner, depth + 1, variables.clone())?);
    }
    if depth > 0 {
        all.iter_mut().for_each(|simple| simple.nested = true);
    }
    Some(all)
}

/// Takes off what stands in front of the program that is really run.
fn unwrap(mut simple: Simple) -> Simple {
    loop {
        let Some(first) = simple.words.first() else { return simple };
        if assignment(&first.text).is_some() || KEYWORDS.contains(&first.text.as_str()) {
            simple.words.remove(0);
        } else if WRAPPERS.contains(&first.program()) && simple.words.len() > 1 {
            simple.fed |= first.program() == "xargs";
            let options = simple.words[1..].iter().take_while(|word| {
                word.text.starts_with('-') || word.text.starts_with(|c: char| c.is_ascii_digit()) || word.text == "{}"
            });
            let skipped = 1 + options.count();
            simple.words.drain(..skipped);
        } else {
            return simple;
        }
    }
}

/// The variables that a command fills with a new temporary folder.
pub fn temporary_names(command: &str) -> Vec<String> {
    let before = command.match_indices("=$(mktemp").chain(command.match_indices("=\"$(mktemp"));
    let name = |end: usize| {
        let start = command[..end].rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |at| at + 1);
        command[start..end].to_owned()
    };
    before.map(|(end, _)| name(end)).filter(|name| !name.is_empty()).chain(["TMPDIR".to_owned()]).collect()
}

/// What becomes of the word after a `>` or a `<`.
enum Target {
    Written,
    Added,
    Input,
    Nothing,
}

impl Simple {
    /// Takes the word that has just ended.
    fn take(&mut self, word: &mut Option<Word>, target: &mut Option<Target>) {
        let Some(word) = word.take() else { return };
        match target.take() {
            None => self.words.push(word),
            Some(Target::Written) => self.writes.push(word),
            Some(Target::Added) => self.adds.push(word),
            Some(Target::Input) => self.input.push_str(&word.text),
            Some(Target::Nothing) => {}
        }
    }
}

struct Reader {
    rest: Vec<char>,
    at: usize,
    found: Vec<Simple>,
    /// Commands whose output is put into words.
    inner: Vec<String>,
    groups: usize,
}

impl Reader {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.rest.get(self.at + ahead).copied()
    }

    fn run(&mut self) -> Option<()> {
        let mut simple = Simple::default();
        let mut word: Option<Word> = None;
        let mut target: Option<Target> = None;
        // The ends of texts that start on the next line, with the command they go to.
        let mut texts: Vec<(String, bool)> = Vec::new();
        let mut waiting: Option<usize> = None;

        while let Some(c) = self.peek(0) {
            self.at += 1;
            match c {
                '\\' => {
                    let next = self.peek(0);
                    self.at += 1;
                    if let Some(next) = next.filter(|next| *next != '\n') {
                        word.get_or_insert_default().text.push(next);
                    }
                }
                '\'' => {
                    let word = word.get_or_insert_default();
                    loop {
                        let next = self.peek(0)?;
                        self.at += 1;
                        if next == '\'' {
                            break;
                        }
                        word.text.push(next);
                    }
                }
                '"' => {
                    let mut word_now = word.take().unwrap_or_default();
                    loop {
                        let next = self.peek(0)?;
                        self.at += 1;
                        match next {
                            '"' => break,
                            '\\' => {
                                word_now.text.extend(self.peek(0));
                                self.at += 1;
                            }
                            '$' | '`' => self.expansion(next, &mut word_now)?,
                            _ => word_now.text.push(next),
                        }
                    }
                    word = Some(word_now);
                }
                '$' | '`' => {
                    let mut word_now = word.take().unwrap_or_default();
                    self.expansion(c, &mut word_now)?;
                    word_now.splits = true;
                    word = Some(word_now);
                }
                '#' if word.is_none() => {
                    while self.peek(0).is_some_and(|next| next != '\n') {
                        self.at += 1;
                    }
                }
                '<' if self.peek(0) == Some('<') && self.peek(1) != Some('<') => {
                    simple.take(&mut word, &mut target);
                    self.at += 1;
                    let indented = self.peek(0) == Some('-');
                    self.at += usize::from(indented);
                    texts.push((self.delimiter()?, indented));
                }
                '<' | '>' => {
                    // The number of a stream, as in `2>`, is no argument.
                    if word.as_ref().is_some_and(|word| !word.text.chars().all(|c| c.is_ascii_digit())) {
                        simple.take(&mut word, &mut target);
                    }
                    word = None;
                    let mut sign = String::from(c);
                    while let Some(next) = self.peek(0).filter(|next| matches!(next, '<' | '>' | '&' | '|')) {
                        sign.push(next);
                        self.at += 1;
                    }
                    while self.peek(0).is_some_and(|next| matches!(next, ' ' | '\t')) {
                        self.at += 1;
                    }
                    target = match sign.as_str() {
                        _ if self.peek(0) == Some('(') => None, // A command in place of a file.
                        ">" | ">|" => Some(Target::Written),
                        ">>" => Some(Target::Added),
                        "<<<" => Some(Target::Input),
                        _ => Some(Target::Nothing),
                    };
                }
                '&' if self.peek(0) == Some('>') => simple.take(&mut word, &mut target), // It belongs to the sign.
                ' ' | '\t' | '\r' => simple.take(&mut word, &mut target),
                '\n' | ';' | '|' | '&' | '(' | ')' => {
                    simple.take(&mut word, &mut target);
                    target = None;
                    simple.nested = self.groups > 0;
                    match c {
                        '(' => self.groups += 1,
                        ')' => self.groups = self.groups.saturating_sub(1),
                        _ => {}
                    }
                    let done = std::mem::take(&mut simple);
                    let mut index = None;
                    if !done.is_empty() {
                        self.found.push(done);
                        index = Some(self.found.len() - 1);
                    }
                    if !texts.is_empty() && waiting.is_none() {
                        waiting = index;
                    }
                    if c == '\n' {
                        for (end, indented) in std::mem::take(&mut texts) {
                            let text = self.text_until(&end, indented)?;
                            if let Some(owner) = waiting.and_then(|index| self.found.get_mut(index)) {
                                owner.input.push_str(&text);
                            }
                        }
                        waiting = None;
                    }
                }
                '*' | '?' | '[' | '~' => {
                    let word = word.get_or_insert_default();
                    word.text.push(c);
                    word.pattern = true;
                }
                _ => word.get_or_insert_default().text.push(c),
            }
        }
        simple.take(&mut word, &mut target);
        simple.nested = self.groups > 0;
        if !simple.is_empty() {
            self.found.push(simple);
        }
        texts.is_empty().then_some(())
    }

    /// `$name`, `${name}`, `$(command)` or a command in backticks, after its first character.
    fn expansion(&mut self, start: char, word: &mut Word) -> Option<()> {
        word.expands = true;
        // What a command fills in is marked in the same way for both ways to write it.
        word.text.push(if self.peek(0) == Some('(') { '`' } else { start });
        if start == '`' {
            let end = self.rest[self.at..].iter().position(|c| *c == '`')?;
            self.inner.push(self.rest[self.at..self.at + end].iter().collect());
            self.at += end + 1;
        } else if self.peek(0) == Some('(') {
            let begin = self.at + 1;
            let mut open = 0;
            let mut quote = None;
            loop {
                let c = self.peek(0)?;
                self.at += 1;
                match (quote, c) {
                    (Some(q), _) if c == q => quote = None,
                    (Some(_), _) => {}
                    (None, '\'' | '"') => quote = Some(c),
                    (None, '(') => open += 1,
                    (None, ')') => open -= 1,
                    _ => {}
                }
                if open == 0 {
                    break;
                }
            }
            self.inner.push(self.rest[begin..self.at - 1].iter().collect());
        }
        Some(())
    }

    /// The word after `<<`, whose quotes don't belong to it.
    fn delimiter(&mut self) -> Option<String> {
        while self.peek(0) == Some(' ') {
            self.at += 1;
        }
        let mut text = String::new();
        while let Some(c) = self.peek(0).filter(|c| !c.is_whitespace() && !matches!(c, ';' | '|' | '&' | ')' | '>' | '<')) {
            self.at += 1;
            if !matches!(c, '\'' | '"' | '\\') {
                text.push(c);
            }
        }
        (!text.is_empty()).then_some(text)
    }

    fn text_until(&mut self, end: &str, indented: bool) -> Option<String> {
        let mut text = String::new();
        loop {
            if self.at >= self.rest.len() {
                return None;
            }
            let line: String = self.rest[self.at..].iter().take_while(|c| **c != '\n').collect();
            self.at += line.chars().count() + 1;
            if line == end || (indented && line.trim_start_matches('\t') == end) {
                // What follows on the next line is a new command.
                return Some(text);
            }
            text.push_str(&line);
            text.push('\n');
        }
    }
}
