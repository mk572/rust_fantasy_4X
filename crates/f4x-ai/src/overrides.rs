//! Environment overrides of the AI levers.

use f4x_def::rules::lever::OverrideError;

pub(crate) type Override = (String, String);

pub(crate) struct Family {
    pub prefix: &'static str,
    pub kind: &'static str,
    pub other: &'static str,
}

pub(crate) const STRATEGIC: Family = Family {
    prefix: "AIS_",
    kind: "strategic",
    other: "the battle AI's overrides are AIK_<NAME>",
};

pub(crate) const BATTLE: Family = Family {
    prefix: "AIK_",
    kind: "battle",
    other: "the strategic AI's overrides are AIS_<NAME>",
};

pub(crate) type Set<L> = fn(&mut L, &str, &str) -> Result<(), OverrideError>;

#[derive(Debug, Default)]
pub(crate) struct Sorted {
    pub taken: Vec<Override>,
    pub refused: Vec<Override>,
    pub unknown: Vec<String>,
}

impl Sorted {
    pub fn warnings(&self, family: &Family) -> Vec<String> {
        let Family {
            prefix,
            kind,
            other,
        } = family;
        let refused = self.refused.iter().map(|(name, text)| {
            format!("{prefix}{name}={text} is no value for this lever; the content's is used")
        });
        let unknown = self
            .unknown
            .iter()
            .map(|name| format!("{prefix}{name} names no {kind} lever; it is ignored ({other})"));
        refused.chain(unknown).collect()
    }
}

pub(crate) fn sort_out<L: Clone>(
    family: &Family,
    levers: &L,
    set: Set<L>,
    vars: impl Iterator<Item = (String, String)>,
) -> Sorted {
    let mut sorted = Sorted::default();
    for (var, text) in vars {
        let Some(name) = var.strip_prefix(family.prefix) else {
            continue;
        };
        match set(&mut levers.clone(), name, &text) {
            Ok(()) => sorted.taken.push((name.to_string(), text)),
            Err(OverrideError::BadValue) => sorted.refused.push((name.to_string(), text)),
            Err(OverrideError::UnknownLever) => sorted.unknown.push(name.to_string()),
        }
    }
    sorted
}

pub(crate) fn from_environment<L: Clone>(
    family: &Family,
    levers: &L,
    set: Set<L>,
) -> Vec<Override> {
    let vars = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.to_string_lossy().into_owned())));
    let sorted = sort_out(family, levers, set, vars);
    for warning in sorted.warnings(family) {
        eprintln!("{warning}");
    }
    sorted.taken
}

pub(crate) fn overridden<L>(mut levers: L, set: Set<L>, overrides: &[Override]) -> L {
    for (name, text) in overrides {
        if set(&mut levers, name, text).is_err() {
            continue;
        }
    }
    levers
}
