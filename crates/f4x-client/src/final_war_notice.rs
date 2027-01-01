//! The notice that the Final War has begun (an option of the game): the `Notify2` strip over the map, closed by a
//! click or a key.

use crate::frame::Layout;
use crate::input::Input;
use crate::modal::{keep, Modal};
use crate::view::App;

const TOP: f32 = 60.0;

pub(crate) struct FinalWarNotice;

impl Modal for FinalWarNotice {
    fn kind(&self) -> &'static str {
        "final_war_notice"
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        let text = app.text(if app.is_hotseat() {
            "hotseat.final_war"
        } else {
            "diplomacy.final_war"
        });
        let color = crate::event_popup::GREEN;
        let closed = app.notify2_box(&Layout::new(), TOP, color, &text, |_, _, _| {}, input);
        keep((!closed).then_some(*self))
    }
}
