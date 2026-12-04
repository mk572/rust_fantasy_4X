use f4x_battle::testutil::*;
use f4x_battle::battle::{BattleCommand, SpellAim};
#[test]
fn scratch() {
    let (mut b, _) = Case::new(&[104], &[135], 1155).build();
    let w = StubWorld::sourced(&b);
    let r = act(&mut b, &w, BattleCommand::Cast { spell: spell_id(91), aim: SpellAim::Unit(1), mana: 1 << 31 });
    eprintln!("{r:?}");
}
