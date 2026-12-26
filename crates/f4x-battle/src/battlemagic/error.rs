//! Why a spell cannot be cast in a battle.

use f4x_def::rules::target_error::TargetError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellError {
    NeedsGame,
    NoWizard,
    AlreadyCast,
    NotKnown,
    NotForBattle,
    Unsupported,
    TooExpensive,
    TooLittle,
    Target(TargetError),
    NoRoom,
    AlreadyUp,
    AlreadyEnchanted,
    NotCumulative,
    AlreadyAble,
    Immune,
    Warded,
}

impl SpellError {
    pub fn is_pointless(self) -> bool {
        matches!(
            self,
            Self::AlreadyEnchanted | Self::AlreadyAble | Self::Immune
        )
    }
}

impl SpellError {
    pub fn key(self) -> &'static str {
        match self {
            Self::NeedsGame => "refuse_battle.spell_error_needs_game",
            Self::NoWizard => "refuse_battle.spell_error_no_wizard",
            Self::AlreadyCast => "refuse_battle.spell_error_already_cast",
            Self::NotKnown => "refuse_battle.spell_error_not_known",
            Self::NotForBattle => "refuse_battle.spell_error_not_for_battle",
            Self::Unsupported => "refuse_battle.spell_error_unsupported",
            Self::TooExpensive => "refuse_battle.spell_error_too_expensive",
            Self::TooLittle => "refuse_battle.spell_error_too_little",
            Self::Target(e) => e.key(),
            Self::NoRoom => "refuse_battle.spell_error_no_room",
            Self::AlreadyUp => "refuse_battle.spell_error_already_up",
            Self::AlreadyEnchanted => "refuse_battle.spell_error_already_enchanted",
            Self::NotCumulative => "refuse_battle.spell_error_not_cumulative",
            Self::AlreadyAble => "refuse_battle.spell_error_already_able",
            Self::Immune => "refuse_battle.spell_error_immune",
            Self::Warded => "refuse_battle.spell_error_warded",
        }
    }
}
