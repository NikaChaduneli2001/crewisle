//! Reads a shell command into the simple commands it is made of, without running anything.

use std::path::Path;

/// Words that come before a command without being one.
const KEYWORDS: [&str; 12] = ["if", "then", "elif", "else", "while", "until", "do", "!", "{", "}", "fi", "done"];
/// Programs that run the command that follows them.
const WRAPPERS: [&str; 8] = ["command", "nohup", "env", "time", "nice", "exec", "timeout", "xargs"];
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "eval", "ssh"];
const MAX_DEPTH: usize = 6;

#[derive(Debug, Default, Clone)]
pub struct Word {
    /// Without its quotes.
    pub text: String,
    /// It stands for exactly this text: nothing in it is filled in or matched by the shell.
    pub literal: bool,
    /// A variable or another command fills in a part.
    pub expands: bool,
}

impl Word {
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
    read_nested(command, 0)
}

fn read_nested(command: &str, depth: usize) -> Option<Vec<Simple>> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut reader = Reader { rest: command.chars().collect(), at: 0, found: Vec::new(), inner: Vec::new(), groups: 0 };
    reader.run()?;
    let mut all = Vec::new();
    for simple in reader.found {
        let simple = unwrap(simple);
        if SHELLS.contains(&simple.program()) {
            // What a shell is given to run, as text or as its input.
            let words = simple.words.iter().skip(1).map(|word| &word.text).filter(|text| text.contains(' '));
            for text in words.chain([&simple.input]) {
                let remote = simple.program() == "ssh";
                all.extend(read_nested(text, depth + 1)?.into_iter().map(|it| Simple { remote: remote || it.remote, ..it }));
            }
        }
        all.push(simple);
    }
    for inner in reader.inner {
        all.extend(read_nested(&inner, depth + 1)?);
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
        let is_assignment = first.text.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if is_assignment || KEYWORDS.contains(&first.text.as_str()) {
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
                        word.get_or_insert_with(literal).text.push(next);
                    }
                }
                '\'' => {
                    let word = word.get_or_insert_with(literal);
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
                    let mut word_now = word.take().unwrap_or_else(literal);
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
                    let mut word_now = word.take().unwrap_or_else(literal);
                    self.expansion(c, &mut word_now)?;
                    word = Some(word_now);
                }
                '#' if word.is_none() => {
                    while self.peek(0).is_some_and(|next| next != '\n') {
                        self.at += 1;
                    }
                }
                '<' if self.peek(0) == Some('<') && self.peek(1) != Some('<') => {
                    simple.words.extend(word.take());
                    self.at += 1;
                    let indented = self.peek(0) == Some('-');
                    self.at += usize::from(indented);
                    texts.push((self.delimiter()?, indented));
                }
                '<' | '>' => {
                    // The number of a stream, as in `2>`, is no argument.
                    if word.as_ref().is_some_and(|word| !word.text.chars().all(|c| c.is_ascii_digit())) {
                        simple.words.extend(word.take());
                    }
                    word = None;
                    while self.peek(0).is_some_and(|next| matches!(next, '<' | '>' | '&' | '|' | ' ')) {
                        self.at += 1;
                    }
                    while self.peek(0).is_some_and(|next| !next.is_whitespace() && !matches!(next, ';' | '|' | '&' | '(' | ')' | '\'' | '"')) {
                        self.at += 1;
                    }
                }
                ' ' | '\t' | '\r' => simple.words.extend(word.take()),
                '\n' | ';' | '|' | '&' | '(' | ')' => {
                    simple.words.extend(word.take());
                    simple.nested = self.groups > 0;
                    match c {
                        '(' => self.groups += 1,
                        ')' => self.groups = self.groups.saturating_sub(1),
                        _ => {}
                    }
                    let done = std::mem::take(&mut simple);
                    let mut index = None;
                    if !done.words.is_empty() {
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
                    let word = word.get_or_insert_with(literal);
                    word.text.push(c);
                    word.literal = false;
                }
                _ => word.get_or_insert_with(literal).text.push(c),
            }
        }
        simple.words.extend(word.take());
        simple.nested = self.groups > 0;
        if !simple.words.is_empty() {
            self.found.push(simple);
        }
        texts.is_empty().then_some(())
    }

    /// `$name`, `${name}`, `$(command)` or a command in backticks, after its first character.
    fn expansion(&mut self, start: char, word: &mut Word) -> Option<()> {
        (word.literal, word.expands) = (false, true);
        word.text.push(start);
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

fn literal() -> Word {
    Word { literal: true, ..Default::default() }
}
