//! Finding the spell that does a thing the code knows by name: the hooks of the effects are built
//! into the code, the spells that use them are the setting's.

use f4x_def::rules::Rules;

/// The number of the spell whose effects call `hook`, with `arg` as its first argument if given.
pub(crate) fn spell_of(rules: &Rules, hook: &str, arg: Option<&str>) -> Option<u16> {
    rules
        .spells
        .defs()
        .iter()
        .find(|d| {
            d.hook_args(hook)
                .is_some_and(|a| arg.is_none_or(|arg| a.first().is_some_and(|f| f == arg)))
        })
        .map(|d| d.num)
}
