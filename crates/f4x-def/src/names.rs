//! The names a new game is dealt; supplied by the client.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::text::Gender;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameBundle {
    pub cities: BTreeMap<u16, Vec<String>>,
    pub heroes: BTreeMap<u16, Vec<String>>,
    pub rivals: Vec<Vec<(String, Gender)>>,
}

impl NameBundle {
    pub fn city(&self, race_num: u16, race_id: &str, index: usize) -> String {
        match self.cities.get(&race_num).filter(|l| !l.is_empty()) {
            Some(list) => list[index % list.len()].clone(),
            None => format!("{race_id}_city_{index:02}"),
        }
    }

    pub fn hero(&self, unit_num: u16, unit_id: &str) -> String {
        self.heroes
            .get(&unit_num)
            .and_then(|l| l.first())
            .cloned()
            .unwrap_or_else(|| unit_id.to_string())
    }
}
