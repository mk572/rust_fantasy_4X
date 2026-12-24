//! The box that announces a finished building (`City_Built_Building_Message` in ReMoM `CityScr.c`):
//! the green `Notify2` strip over the map, with the grass picture of `backgrnd` 10 in the picture
//! box and the building's own picture centred on it.

use crate::input::Input;
use crate::text::Args;
use f4x_def::rules::BuildingId;
use macroquad::prelude::*;

use crate::audio::{music, Track};
use crate::frame::Layout;
use crate::modal::{keep, kind, Modal};
use crate::view::{App, HUMAN};

const TOP: f32 = 60.0;
const CELL: (f32, f32) = (41.0, 43.0);
#[derive(Debug, Clone, Copy)]
pub(crate) struct BuildIn {
    pub city: hecs::Entity,
    pub idx: crate::cityscape::Cell,
    pub started: Option<f64>,
}

pub(crate) struct BuiltNotice {
    city: hecs::Entity,
    building: BuildingId,
}

impl Modal for BuiltNotice {
    fn kind(&self) -> &'static str {
        kind::BUILT
    }
    fn music(&self) -> Option<Track> {
        Some(Track::piece(music::BUILDING_FINISHED))
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.built_popup_frame(*self, input))
    }
}

pub(crate) struct FinishedNotice {
    pub city: hecs::Entity,
    pub item: f4x_core::city::production::ProductionItem,
}

impl Modal for FinishedNotice {
    fn kind(&self) -> &'static str {
        kind::BUILT
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.finished_popup_frame(*self, input))
    }
}

impl App {
    pub fn open_test_built(&mut self, id: u16) {
        let Some(building) = self.game.content().rules.buildings.id_numbered(id) else {
            eprintln!("unknown building {id}");
            return;
        };
        let Some(city) = self.game.economy().cities().first().map(|c| c.0) else {
            return;
        };
        self.modals.enqueue(BuiltNotice { city, building });
    }

    pub(crate) fn announce_built(&mut self, city: hecs::Entity, building: BuildingId) {
        if self.game.economy().city_owner(city) == Some(HUMAN) {
            self.modals.enqueue(BuiltNotice { city, building });
        }
    }

    pub(crate) fn finished_popup_frame(
        &mut self,
        FinishedNotice { city, item }: FinishedNotice,
        input: &Input,
    ) -> Option<FinishedNotice> {
        let lay = Layout::new();
        let text = self.text_with(
            "log.production_complete",
            &Args::new()
                .text("city", self.city_name(city))
                .term("item", self.item_term(item)),
        );
        let closed = self.notify2_box(
            &lay,
            TOP,
            crate::event_popup::GREEN,
            &text,
            |_, _, _| {},
            input,
        );
        (!closed).then_some(FinishedNotice { city, item })
    }

    pub(crate) fn built_popup_frame(
        &mut self,
        BuiltNotice { city, building }: BuiltNotice,
        input: &Input,
    ) -> Option<BuiltNotice> {
        let lay = Layout::new();
        let def = self.game.content().rules.buildings.get(building);
        let name = self.names.building_term(def.num);
        let picture = self.building_picture(building.num());
        let text = self.text_with(
            "city.built",
            &Args::new()
                .term("size", self.city_size_term(city))
                .text("city", self.city_name(city))
                .term("building", name),
        );
        let closed = self.notify2_box(
            &lay,
            TOP,
            crate::event_popup::GREEN,
            &text,
            |app, lay, x| {
                app.draw_pic(lay, "backgrnd", 10, 0, x, TOP + 8.0);
                let Some((source, entry)) = &picture else {
                    return;
                };
                let (left, top, width, height) = app.picture_extent(source, *entry);
                let at_x = x + (CELL.0 - width) / 2.0 - left;
                let at_y = TOP + 8.0 + (CELL.1 - height) / 2.0 - top;
                app.draw_pic(lay, source, *entry, 0, at_x, at_y);
            },
            input,
        );
        if closed {
            self.build_in = Some(BuildIn {
                city,
                idx: crate::cityscape::Cell::Building(building.num()),
                started: None,
            });
            return None;
        }
        Some(BuiltNotice { city, building })
    }

    fn picture_extent(&mut self, lbx: &str, entry: usize) -> (f32, f32, f32, f32) {
        let Some(img) = self.art.pixels(lbx, entry, 0) else {
            return (0.0, 0.0, 0.0, 0.0);
        };
        let (w, h) = (usize::from(img.width), usize::from(img.height));
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if img.bytes[(y * w + x) * 4 + 3] > 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        let k = f32::from(crate::resolution::art_scale());
        if x1 <= x0 {
            return (0.0, 0.0, w as f32 / k, h as f32 / k);
        }
        (
            x0 as f32 / k,
            y0 as f32 / k,
            (x1 - x0) as f32 / k,
            (y1 - y0) as f32 / k,
        )
    }
}
