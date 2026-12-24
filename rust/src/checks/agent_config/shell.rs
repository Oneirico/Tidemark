//! Shell text as commands (#162): a command may run over several lines, by a
//! `\` at a line's end or an operator the next line completes. A comment, a
//! heredoc's body and quoted text continue nothing: they are no command.
//!
//! Read a character at a time and not by the Bash grammar: a skill's blocks
//! are as often a fragment or another shell's, and only line ends are asked for.

/// Whose rules for a line's end.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// `sh` and its kin: `\` continues a line.
    Posix,
    /// `` ` `` continues a line, and a line that opens with `|` goes on with the last.
    PowerShell,
}

/// The dialect of the script at `rel`; None for a file that is no shell's.
pub fn dialect(rel: &str, text: &str) -> Option<Dialect> {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_lowercase();
    match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("sh" | "bash" | "zsh" | "ksh" | "fish") => Some(Dialect::Posix),
        Some("ps1" | "psm1") => Some(Dialect::PowerShell),
        // `RUN curl … | sh`: a Dockerfile's commands are the shell's.
        _ if name.starts_with("dockerfile") => Some(Dialect::Posix),
        None => text.lines().next().filter(|l| l.starts_with("#!") && l.contains("sh")).map(|_| Dialect::Posix),
        Some(_) => None,
    }
}

/// One command as the shell joins it.
#[derive(Default)]
pub struct Command {
    /// Its lines, 0-based: not always the ones after each other, as a
    /// heredoc's body may stand between them.
    pub rows: Vec<usize>,
    /// The lines joined, comments left out.
    pub text: String,
    /// `text` with quoted text masked, byte for byte as long: what the shell
    /// itself reads.
    pub code: String,
    /// Where each line starts in `text`.
    starts: Vec<usize>,
}

impl Command {
    /// The 0-based line `at` is on.
    pub fn row(&self, at: usize) -> usize {
        let line = self.starts.partition_point(|s| *s <= at).saturating_sub(1);
        self.rows.get(line).copied().unwrap_or_default()
    }

    /// The text of the lines from the one `range` starts on to the one it ends on.
    pub fn lines(&self, range: std::ops::Range<usize>) -> impl Iterator<Item = &str> {
        let ends = self.starts.iter().skip(1).copied().chain([self.text.len()]);
        let lines = self.starts.iter().copied().zip(ends);
        lines
            .filter(move |(start, end)| *start < range.end && *end > range.start)
            .filter_map(|(start, end)| self.text.get(start..end))
    }
}

/// What the next character is inside of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Within {
    Single,
    Double,
    /// `( … )`, a subshell or a substitution: code again.
    Parens,
}

/// How a line ends.
enum End {
    /// Its command ends with it.
    Here,
    /// The next line goes on with it.
    Continues,
}

struct Reader {
    dialect: Dialect,
    within: Vec<Within>,
    /// The heredocs opened on this line, by their delimiters.
    heredocs: Vec<String>,
}

/// The commands of `text` that run over more than one line, in order. Every
/// other line is one of its own, whatever it holds.
pub fn commands(text: &str, dialect: Dialect) -> Vec<Command> {
    let lines: Vec<&str> = text.lines().collect();
    let mut reader = Reader { dialect, within: Vec::new(), heredocs: Vec::new() };
    let mut out: Vec<Command> = Vec::new();
    let mut open: Option<Command> = None;
    let mut row = 0;
    while let Some(line) = lines.get(row) {
        let mut command = open.take().unwrap_or_default();
        command.rows.push(row);
        command.starts.push(command.text.len());
        let end = reader.line(line, &mut command);
        row += 1;
        let next = lines.get(row).map(|l| l.trim_start());
        let piped = dialect == Dialect::PowerShell && reader.in_code() && next.is_some_and(|l| l.starts_with('|'));
        if piped {
            command.push(' ', false);
        }
        if piped || matches!(end, End::Continues) {
            open = Some(command);
        } else {
            out.push(command);
        }
        for delimiter in std::mem::take(&mut reader.heredocs) {
            let rest = lines.get(row..).unwrap_or_default();
            // Never closed: a `<<` that opened no heredoc.
            row += rest.iter().position(|l| l.trim() == delimiter).map_or(0, |body| body + 1);
        }
    }
    out.extend(open);
    out.retain(|c| c.rows.len() > 1);
    out
}

impl Reader {
    fn in_code(&self) -> bool {
        matches!(self.within.last(), None | Some(Within::Parens))
    }

    /// Adds `line` to `command`, up to a comment.
    fn line(&mut self, line: &str, command: &mut Command) -> End {
        let mut word_starts = true;
        let mut chars = line.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let escapes = self.escapes(c);
            if escapes && chars.peek().is_none() {
                return End::Continues;
            }
            let comment = c == '#' && word_starts;
            if comment && self.in_code() {
                break;
            }
            word_starts = c.is_whitespace() || ";|&()".contains(c);
            let quoted = !self.in_code() && !self.closes(c) && !self.substitutes(line, at);
            command.push(c, quoted || escapes);
            if escapes {
                command.push_escaped(chars.next().map(|(_, c)| c));
                continue;
            }
            self.heredoc(line, at);
            self.enter(line, at, c);
        }
        if command.awaits_more() {
            command.push(' ', false);
            return End::Continues;
        }
        End::Here
    }

    /// Whether `c` takes the meaning of the character after it, or of the line's end.
    fn escapes(&self, c: char) -> bool {
        let escape = if self.dialect == Dialect::Posix { '\\' } else { '`' };
        c == escape && self.within.last() != Some(&Within::Single)
    }

    /// Whether `c` is the quote that closes what it is in.
    fn closes(&self, c: char) -> bool {
        matches!((self.within.last(), c), (Some(Within::Single), '\'') | (Some(Within::Double), '"'))
    }

    /// Whether `$(` is at `at` in double quotes: code inside them.
    fn substitutes(&self, line: &str, at: usize) -> bool {
        let rest = line.get(at..).unwrap_or_default();
        let opened = line.get(..at).is_some_and(|before| before.ends_with('$')) && rest.starts_with('(');
        self.within.last() == Some(&Within::Double) && (opened || rest.starts_with("$("))
    }

    /// Goes into, or out of, what `c` opens or closes.
    fn enter(&mut self, line: &str, at: usize, c: char) {
        if self.closes(c) || (c == ')' && self.within.last() == Some(&Within::Parens)) {
            self.within.pop();
        } else if self.in_code() {
            self.within.extend(match c {
                '\'' => Some(Within::Single),
                '"' => Some(Within::Double),
                '(' => Some(Within::Parens),
                _ => None,
            });
        } else if c == '(' && self.substitutes(line, at) {
            self.within.push(Within::Parens);
        }
    }

    /// Notes the heredoc `<<EOF`, `<<-'EOF'` opens at `at`; `<<<` is no heredoc.
    fn heredoc(&mut self, line: &str, at: usize) {
        let before = line.get(..at).unwrap_or_default();
        let Some(rest) = line.get(at..).and_then(|r| r.strip_prefix("<<")) else { return };
        if self.dialect != Dialect::Posix || !self.in_code() || before.ends_with('<') {
            return;
        }
        let rest = rest.strip_prefix('-').unwrap_or(rest).trim_start().trim_start_matches(['\'', '"', '\\']);
        let word: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        if word.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            self.heredocs.push(word);
        }
    }
}

impl Command {
    /// Whether it ends with an operator that needs a command after it: one in
    /// quotes is masked.
    fn awaits_more(&self) -> bool {
        let code = self.code.trim_end();
        code.ends_with('|') || code.ends_with("&&")
    }

    fn push(&mut self, c: char, masked: bool) {
        self.text.push(c);
        if masked {
            self.code.extend(std::iter::repeat_n('_', c.len_utf8()));
        } else {
            self.code.push(c);
        }
    }

    /// Adds a character an escape took the meaning of.
    fn push_escaped(&mut self, escaped: Option<char>) {
        if let Some(c) = escaped {
            self.push(c, true);
        }
    }
}

#[cfg(test)]
mod tests;
