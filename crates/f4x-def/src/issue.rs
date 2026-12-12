//! What is wrong with a content file, as data: the file, where in it, what kind of thing, the values
//! the message needs, and what the game does about it (`docs/content-policy.md`).
//!
//! `f4x-def` never writes the sentence the player reads: the client turns an issue into text with the
//! key of its kind (`IssueKind::text_key`) and the details as parameters (task 768). [`Display`] is the
//! plain English form for the tools and the log.
//!
//! Tests: `tests/it/` (`docs/f4x-def-test-design.md`).

use std::fmt;

/// What sort of thing is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IssueKind {
    /// A file, a row or a field that must be there is not.
    Missing,
    /// A file that is there cannot be read (a folder, no permission, not UTF-8).
    Unreadable,
    /// The text is not the format at all (a cut file, binary, a syntax error).
    Corrupt,
    /// A value of another type than the field's.
    WrongType,
    /// A value outside what the field allows.
    OutOfRange,
    /// A reference to a row that does not exist.
    Dangling,
    /// A number, an id or a name used twice.
    Duplicate,
    /// A key that no type has (a typo).
    UnknownKey,
    /// Values that are each fine but contradict each other.
    Conflict,
}

impl IssueKind {
    /// The key of the sentence for this kind in the client's texts (`content_issue.<kind>`).
    pub fn text_key(self) -> &'static str {
        match self {
            IssueKind::Missing => "content_issue.missing",
            IssueKind::Unreadable => "content_issue.unreadable",
            IssueKind::Corrupt => "content_issue.corrupt",
            IssueKind::WrongType => "content_issue.wrong_type",
            IssueKind::OutOfRange => "content_issue.out_of_range",
            IssueKind::Dangling => "content_issue.dangling",
            IssueKind::Duplicate => "content_issue.duplicate",
            IssueKind::UnknownKey => "content_issue.unknown_key",
            IssueKind::Conflict => "content_issue.conflict",
        }
    }

    fn label(self) -> &'static str {
        match self {
            IssueKind::Missing => "missing",
            IssueKind::Unreadable => "cannot be read",
            IssueKind::Corrupt => "is not valid",
            IssueKind::WrongType => "has the wrong type",
            IssueKind::OutOfRange => "is out of range",
            IssueKind::Dangling => "refers to nothing",
            IssueKind::Duplicate => "is used twice",
            IssueKind::UnknownKey => "is a key nothing has",
            IssueKind::Conflict => "contradicts the rest",
        }
    }
}

/// The parts of the content that a bad row may be dropped from without refusing the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Element {
    Wizard,
    Help,
    Item,
    /// A picture or a sound a mod's row names that no layer has: the row plays without it.
    Asset,
}

/// What the game does about an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// The game does not start (or the save does not load).
    Refuse,
    /// The game plays without that element.
    Degrade(Element),
}

/// One problem with the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentIssue {
    /// The file, as the content folder names it (`units.ron`), or the path when it is outside it.
    pub file: String,
    /// Where in the file: a row and a field (`units[12].cost`, `unit 12: cost`), a line and a column
    /// for a syntax error, empty for the whole file.
    pub at: String,
    pub kind: IssueKind,
    /// The number of the row the issue is about, for the files whose rows may be dropped
    /// ([`Element`]); `None` when the issue is about the file or about no row.
    pub row: Option<u16>,
    /// The values the sentence of the kind needs, in order: what was found, what is allowed, the name
    /// that does not exist.
    pub detail: Vec<String>,
    pub outcome: Outcome,
}

impl ContentIssue {
    /// An issue that refuses the game.
    pub fn new(file: impl Into<String>, at: impl Into<String>, kind: IssueKind) -> Self {
        ContentIssue {
            file: file.into(),
            at: at.into(),
            kind,
            row: None,
            detail: Vec::new(),
            outcome: Outcome::Refuse,
        }
    }

    /// The same, about the row numbered `row`.
    pub fn about_row(mut self, row: u16) -> Self {
        self.row = Some(row);
        self
    }

    /// The same, with the game playing on without the element.
    pub fn degrading(mut self, element: Element) -> Self {
        self.outcome = Outcome::Degrade(element);
        self
    }

    /// The same with its values.
    pub fn with(mut self, detail: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.detail = detail.into_iter().map(Into::into).collect();
        self
    }
}

impl fmt::Display for ContentIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.file.is_empty() {
            write!(f, "{}: ", self.file)?;
        }
        if !self.at.is_empty() {
            write!(f, "{}: ", self.at)?;
        }
        let d = self.detail.as_slice();
        match (self.kind, d) {
            (IssueKind::Conflict, [sentence]) => write!(f, "{sentence}"),
            (IssueKind::Dangling, [field, target, value]) => {
                write!(f, "{field} names a {target} that does not exist: {value}")
            }
            (IssueKind::Duplicate, [what, value]) => write!(f, "{what} {value} is used twice"),
            (IssueKind::OutOfRange, [field, found, allowed]) => {
                write!(f, "{field} is {found}, it must be {allowed}")
            }
            (IssueKind::Missing, [field]) if !self.at.is_empty() => write!(f, "{field} is missing"),
            (kind, []) => write!(f, "{}", kind.label()),
            (kind, detail) => write!(f, "{} ({})", kind.label(), detail.join("; ")),
        }
    }
}

/// The issues a check finds, with a method for each kind that fixes what the details are.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Issues(Vec<ContentIssue>, Option<u16>);

impl Issues {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, mut issue: ContentIssue) {
        issue.row = issue.row.or(self.1);
        self.0.push(issue);
    }

    /// The row the issues pushed from now on are about, until it is set to `None`.
    pub fn row(&mut self, row: Option<u16>) {
        self.1 = row;
    }

    /// A reference to a row that does not exist: `field` of the row `at` names a `target` numbered
    /// (or named) `value`.
    pub fn dangling(
        &mut self,
        file: &str,
        at: impl Into<String>,
        field: &str,
        target: &str,
        value: impl fmt::Display,
    ) {
        self.push(ContentIssue::new(file, at, IssueKind::Dangling).with([
            field.to_string(),
            target.to_string(),
            value.to_string(),
        ]));
    }

    /// A number, id or name that is used twice.
    pub fn duplicate(
        &mut self,
        file: &str,
        at: impl Into<String>,
        what: &str,
        value: impl fmt::Display,
    ) {
        self.push(
            ContentIssue::new(file, at, IssueKind::Duplicate)
                .with([what.to_string(), value.to_string()]),
        );
    }

    /// A value outside what the field allows; `allowed` says what it must be.
    pub fn out_of_range(
        &mut self,
        file: &str,
        at: impl Into<String>,
        field: &str,
        found: impl fmt::Display,
        allowed: impl fmt::Display,
    ) {
        self.push(ContentIssue::new(file, at, IssueKind::OutOfRange).with([
            field.to_string(),
            found.to_string(),
            allowed.to_string(),
        ]));
    }

    /// A field, row or table that must be there and is not.
    pub fn missing(&mut self, file: &str, at: impl Into<String>, field: &str) {
        self.push(ContentIssue::new(file, at, IssueKind::Missing).with([field]));
    }

    /// Text that is not the format at all, found by something other than the RON parser; `message`
    /// says what.
    pub fn corrupt(&mut self, file: &str, at: impl Into<String>, message: impl Into<String>) {
        self.push(ContentIssue::new(file, at, IssueKind::Corrupt).with([message.into()]));
    }

    /// Values that are each fine and contradict each other; the sentence says how.
    pub fn conflict(&mut self, file: &str, at: impl Into<String>, sentence: impl Into<String>) {
        self.push(ContentIssue::new(file, at, IssueKind::Conflict).with([sentence.into()]));
    }

    /// The issues of a failed step.
    pub fn extend_error(&mut self, e: ContentError) {
        for i in e.issues {
            self.push(i);
        }
    }

    pub fn extend_opt(&mut self, issue: Option<ContentIssue>) {
        if let Some(i) = issue {
            self.push(i);
        }
    }

    pub fn extend(&mut self, other: Issues) {
        for i in other.0 {
            self.push(i);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, ContentIssue> {
        self.0.iter()
    }

    pub fn into_vec(self) -> Vec<ContentIssue> {
        self.0
    }

    /// `Ok` when nothing was found, else the error with every issue.
    pub fn into_result<T>(self, ok: T) -> Result<T, ContentError> {
        if self.0.is_empty() {
            Ok(ok)
        } else {
            Err(ContentError::new(self.0))
        }
    }
}

/// A load that did not give content: every issue found, not only the first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentError {
    pub issues: Vec<ContentIssue>,
}

impl ContentError {
    pub fn new(issues: Vec<ContentIssue>) -> Self {
        ContentError { issues }
    }

    /// A file that could not be read; `path` is as the caller names it.
    pub fn io(path: &std::path::Path, e: &std::io::Error) -> Self {
        let kind = if e.kind() == std::io::ErrorKind::NotFound {
            IssueKind::Missing
        } else {
            IssueKind::Unreadable
        };
        ContentError::new(vec![ContentIssue::new(
            path.display().to_string(),
            "",
            kind,
        )
        .with([e.to_string()])])
    }

    /// A file whose text does not read as its type. The place is the line and column the parser gives.
    /// An error where the text ends (nothing but blanks after it) is a file cut off, whatever the
    /// parser expected there.
    pub fn parse(file: &str, text: &str, e: &ron::error::SpannedError) -> Self {
        use ron::error::Error as E;
        let message = e.code.to_string();
        let kind = match &e.code {
            E::NoSuchStructField { .. } | E::NoSuchEnumVariant { .. } => IssueKind::UnknownKey,
            E::MissingStructField { .. } => IssueKind::Missing,
            E::DuplicateStructField { .. } => IssueKind::Duplicate,
            E::ExpectedInteger
            | E::ExpectedFloat
            | E::ExpectedBoolean
            | E::ExpectedString
            | E::ExpectedChar
            | E::ExpectedArray
            | E::ExpectedMap
            | E::ExpectedOption
            | E::ExpectedUnit
            | E::ExpectedStructLike
            | E::ExpectedNamedStructLike(_)
            | E::ExpectedDifferentStructName { .. }
            | E::ExpectedDifferentLength { .. }
            | E::InvalidValueForType { .. } => IssueKind::WrongType,
            E::Message(m) if m.starts_with("unknown field") || m.starts_with("unknown variant") => {
                IssueKind::UnknownKey
            }
            E::Message(m) if m.starts_with("missing field") => IssueKind::Missing,
            E::Message(m) if m.starts_with("unknown id") => IssueKind::Dangling,
            E::Message(m) if m.starts_with("duplicate field") => IssueKind::Duplicate,
            E::Message(m) if m.starts_with("invalid type") => IssueKind::WrongType,
            E::Message(m) if m.starts_with("invalid value") => IssueKind::OutOfRange,
            E::IntegerOutOfBounds => IssueKind::OutOfRange,
            _ => IssueKind::Corrupt,
        };
        let kind = if ends_at(text, &e.span.end) {
            IssueKind::Corrupt
        } else {
            kind
        };
        let at = format!("line {}, column {}", e.span.end.line, e.span.end.col);
        ContentError::new(vec![ContentIssue::new(file, at, kind).with([message])])
    }

    /// Whether some issue is of this kind.
    pub fn has(&self, kind: IssueKind) -> bool {
        self.issues.iter().any(|i| i.kind == kind)
    }

    /// Whether some issue is about this file (a path that ends in it counts).
    pub fn mentions(&self, file: &str) -> bool {
        self.issues
            .iter()
            .any(|i| i.file.ends_with(file) || i.at.contains(file))
            || self.to_string().contains(file)
    }
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.issues.as_slice() {
            [one] => write!(f, "content: {one}"),
            many => {
                write!(f, "content has {} problems:", many.len())?;
                many.iter().try_for_each(|i| write!(f, "\n  - {i}"))
            }
        }
    }
}

impl std::error::Error for ContentError {}

/// Whether nothing but blanks follows `at` (line and column counted from 1) in `text`.
fn ends_at(text: &str, at: &ron::error::Position) -> bool {
    let mut lines = text.lines().skip(at.line.saturating_sub(1));
    let Some(line) = lines.next() else {
        return true;
    };
    let rest: String = line.chars().skip(at.col.saturating_sub(1)).collect();
    rest.trim().is_empty() && lines.all(|l| l.trim().is_empty())
}
