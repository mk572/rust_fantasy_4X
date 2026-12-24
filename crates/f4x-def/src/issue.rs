//! What is wrong with a content file, as data (`docs/content-policy.md`).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IssueKind {
    Missing,
    Unreadable,
    Corrupt,
    WrongType,
    OutOfRange,
    Dangling,
    Duplicate,
    UnknownKey,
    Conflict,
}

impl IssueKind {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Element {
    Wizard,
    Help,
    Item,
    Asset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    Refuse,
    Degrade(Element),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentIssue {
    pub file: String,
    pub at: String,
    pub kind: IssueKind,
    pub row: Option<u16>,
    pub detail: Vec<String>,
    pub outcome: Outcome,
}

impl ContentIssue {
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

    pub fn about_row(mut self, row: u16) -> Self {
        self.row = Some(row);
        self
    }

    pub fn degrading(mut self, element: Element) -> Self {
        self.outcome = Outcome::Degrade(element);
        self
    }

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

    pub fn row(&mut self, row: Option<u16>) {
        self.1 = row;
    }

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

    pub fn missing(&mut self, file: &str, at: impl Into<String>, field: &str) {
        self.push(ContentIssue::new(file, at, IssueKind::Missing).with([field]));
    }

    pub fn corrupt(&mut self, file: &str, at: impl Into<String>, message: impl Into<String>) {
        self.push(ContentIssue::new(file, at, IssueKind::Corrupt).with([message.into()]));
    }

    pub fn conflict(&mut self, file: &str, at: impl Into<String>, sentence: impl Into<String>) {
        self.push(ContentIssue::new(file, at, IssueKind::Conflict).with([sentence.into()]));
    }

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

    pub fn into_result<T>(self, ok: T) -> Result<T, ContentError> {
        if self.0.is_empty() {
            Ok(ok)
        } else {
            Err(ContentError::new(self.0))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentError {
    pub issues: Vec<ContentIssue>,
}

impl ContentError {
    pub fn new(issues: Vec<ContentIssue>) -> Self {
        ContentError { issues }
    }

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

    pub fn has(&self, kind: IssueKind) -> bool {
        self.issues.iter().any(|i| i.kind == kind)
    }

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

fn ends_at(text: &str, at: &ron::error::Position) -> bool {
    let mut lines = text.lines().skip(at.line.saturating_sub(1));
    let Some(line) = lines.next() else {
        return true;
    };
    let rest: String = line.chars().skip(at.col.saturating_sub(1)).collect();
    rest.trim().is_empty() && lines.all(|l| l.trim().is_empty())
}
