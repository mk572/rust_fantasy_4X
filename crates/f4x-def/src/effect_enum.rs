//! The macro declaring the enum of a spell hook's effects.

#[macro_export]
macro_rules! effect_enum {
    ($(#[$meta:meta])* $vis:vis enum $name:ident in $hook:expr; $($variant:ident = $text:literal),+ $(,)?) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $name {
            $($variant),+
        }

        impl $name {
            pub const NAMES: &[&'static str] = &[$($text),+];

            pub fn name(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            pub fn named(name: &str) -> Option<$name> {
                match name {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }

            pub fn spell_in(self, rules: &$crate::rules::Rules) -> Option<$crate::rules::SpellId> {
                rules
                    .spells
                    .defs()
                    .iter()
                    .find(|d| self.is_in(d))
                    .map(|d| $crate::rules::SpellId::new(d.num))
            }

            pub fn is_in(self, def: &$crate::rules::SpellDef) -> bool {
                def.hook_args($hook)
                    .is_some_and(|a| a.iter().any(|x| x == self.name()))
            }
        }
    };
}
