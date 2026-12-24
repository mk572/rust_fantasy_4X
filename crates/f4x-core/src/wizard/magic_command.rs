//! Alchemy and abandoning a spell.

use crate::player::Treasury;
use crate::wizard::magic::MagicError;
use crate::wizard::sheet::WizardMut;

pub(crate) fn alchemy(
    percent: i32,
    treasury: &mut Treasury,
    amount: i32,
    gold_to_mana: bool,
) -> Result<(), MagicError> {
    let amount = amount.max(0);
    if gold_to_mana {
        if treasury.gold < amount {
            return Err(MagicError::NotEnoughGold);
        }
        treasury.gold -= amount;
        treasury.mana += amount * percent / 100;
    } else {
        if treasury.mana < amount {
            return Err(MagicError::NotEnoughMana);
        }
        treasury.mana -= amount;
        treasury.gold += amount * percent / 100;
    }
    Ok(())
}

pub(crate) fn cancel_cast(wizard: &mut WizardMut, casting_return: bool) -> Result<(), MagicError> {
    if casting_return {
        return Err(MagicError::NotAvailable);
    }
    wizard.clear_casting();
    Ok(())
}
