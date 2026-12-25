//! The colour sets the original's screens make with `Set_Font_Colors_15`, by number.

#![allow(dead_code)]

pub(crate) const LIST_TITLE_FAR: usize = 16;
pub(crate) const LIST_TITLE_MID: usize = 17;
pub(crate) const LIST_TITLE_NEAR: usize = 18;
pub(crate) const LIST_TITLE: usize = 19;
pub(crate) const LIST_TEXT: usize = 20;
pub(crate) const CITY_LIST_TEXT: usize = 21;
pub(crate) const GOLD_TEXT: usize = 22;
pub(crate) const UV_TITLE: usize = 23;
pub(crate) const UV_STATS: usize = 24;
pub(crate) const UV_LIST: usize = 25;
pub(crate) const PROD_NORMAL: usize = 26;
pub(crate) const PROD_PICKED: usize = 27;
pub(crate) const PROD_BLOCKED: usize = 28;
pub(crate) const CITY_FIG: usize = 29;
pub(crate) const NAME_INPUT: usize = 30;
pub(crate) const SURVEY: usize = 31;
pub(crate) const ITEM_NAME: usize = 32;
pub(crate) const ITEM_SAME: usize = 33;
pub(crate) const ITEM_TITLE: usize = 34;
pub(crate) const CRAFT_POWER_ON: usize = 35;
pub(crate) const CRAFT_POWER_OFF: usize = 36;
pub(crate) const CRAFT_COST: usize = 37;
pub(crate) const UNIT_MARK: usize = 38;
pub(crate) const NOTIFY_TEXT: usize = 39;
pub(crate) const INTRO_COPYRIGHT: usize = 40;
pub(crate) const DIALOG_TEXT: usize = 41;
pub(crate) const HOF_TITLE: usize = 42;
pub(crate) const LEVEL_TITLE: usize = 43;
pub(crate) const LEVEL_TEXT: usize = 44;
pub(crate) const BOOK_NAME: usize = 45;
pub(crate) const BOOK_TITLE: usize = 46;
pub(crate) const BATTLE_NAME_0: usize = 47;
pub(crate) const BATTLE_NAME_1: usize = 48;
pub(crate) const BATTLE_NAME_2: usize = 49;
pub(crate) const BATTLE_NAME_3: usize = 50;
pub(crate) const BATTLE_NAME_4: usize = 51;
pub(crate) const BATTLE_NAME_5: usize = 52;
pub(crate) const ALCHEMY_AMOUNT: usize = 53;
pub(crate) const FLAT_0: usize = 54;
pub(crate) const FLAT_6: usize = 55;
pub(crate) const FLAT_39: usize = 56;
pub(crate) const FLAT_43: usize = 57;
pub(crate) const FLAT_98: usize = 58;
pub(crate) const FLAT_166: usize = 59;
pub(crate) const FLAT_50: usize = 60;
pub(crate) const FLAT_79: usize = 61;
pub(crate) const FLAT_123: usize = 62;
pub(crate) const FLAT_124: usize = 63;
pub(crate) const FLAT_125: usize = 64;
pub(crate) const FLAT_127: usize = 65;
pub(crate) const FLAT_172: usize = 66;
pub(crate) const FLAT_179: usize = 67;
pub(crate) const FLAT_201: usize = 68;
pub(crate) const FLAT_211: usize = 69;
pub(crate) const FLAT_216: usize = 70;
pub(crate) const FLAT_218: usize = 71;
pub(crate) const FLAT_221: usize = 72;
pub(crate) const FLAT_222: usize = 73;
pub(crate) const FLAT_5: usize = 74;
pub(crate) const FLAT_45: usize = 75;
pub(crate) const FLAT_47: usize = 76;
pub(crate) const FLAT_55: usize = 77;
pub(crate) const FLAT_177: usize = 78;
pub(crate) const FLAT_13: usize = 79;
pub(crate) const FLAT_114: usize = 80;
pub(crate) const FLAT_16: usize = 81;
pub(crate) const FLAT_31: usize = 82;
pub(crate) const FLAT_187: usize = 83;
pub(crate) const FLAT_178: usize = 84;
pub(crate) const FLAT_2: usize = 85;
pub(crate) const FLAT_20: usize = 86;
pub(crate) const FLAT_22: usize = 87;
pub(crate) const FLAT_176: usize = 88;
pub(crate) const FLAT_180: usize = 89;
pub(crate) const MENU_WORD: usize = 90;
pub(crate) const MENU_WORD_HOVER: usize = 91;
pub(crate) const PANEL_WORD: usize = 92;
pub(crate) const SELECT_TITLE: usize = 93;
pub(crate) const SELECT_TITLE_SHADOW: usize = 94;
pub(crate) const SELECT_ITEM: usize = 95;
pub(crate) const SELECT_ITEM_HOVER: usize = 96;
pub(crate) const COUNT: usize = 81;

/// A colour not listed panics: add it to `FLATS` and run the script again.
#[expect(clippy::panic, reason = "a number written in the code, not in data")]
pub(crate) fn flat(index: u8) -> usize {
    match index {
        0 => FLAT_0,
        6 => FLAT_6,
        39 => FLAT_39,
        43 => FLAT_43,
        98 => FLAT_98,
        166 => FLAT_166,
        50 => FLAT_50,
        79 => FLAT_79,
        123 => FLAT_123,
        124 => FLAT_124,
        125 => FLAT_125,
        127 => FLAT_127,
        172 => FLAT_172,
        179 => FLAT_179,
        201 => FLAT_201,
        211 => FLAT_211,
        216 => FLAT_216,
        218 => FLAT_218,
        221 => FLAT_221,
        222 => FLAT_222,
        5 => FLAT_5,
        45 => FLAT_45,
        47 => FLAT_47,
        55 => FLAT_55,
        177 => FLAT_177,
        13 => FLAT_13,
        114 => FLAT_114,
        16 => FLAT_16,
        31 => FLAT_31,
        187 => FLAT_187,
        178 => FLAT_178,
        2 => FLAT_2,
        20 => FLAT_20,
        22 => FLAT_22,
        176 => FLAT_176,
        180 => FLAT_180,
        other => panic!("{other}"),
    }
}

#[cfg(test)]
mod tests {
    fn ramp_names() -> Vec<String> {
        let ron = include_str!("../content/font_colour_ramps.ron");
        ron.split("(name: \"")
            .skip(1)
            .filter_map(|part| part.split('"').next())
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn each_name_is_the_set_its_ramp_has_in_the_file_and_none_is_missing() {
        let names = ramp_names();
        assert!(names.len() > 50, "{} ramps read", names.len());
        let source = include_str!("font_ramp.rs");
        let mut seen = std::collections::BTreeSet::new();
        for line in source
            .lines()
            .filter(|l| l.starts_with("pub(crate) const "))
        {
            let rest = line.trim_start_matches("pub(crate) const ");
            let (name, number) = rest.split_once(": usize = ").expect("a const of usize");
            let number: usize = number.trim_end_matches(';').parse().expect("a number");
            if name == "COUNT" {
                assert_eq!(
                    number,
                    names.len(),
                    "COUNT is the number of ramps the file has"
                );
                continue;
            }
            assert!(
                seen.insert(number),
                "{name}: the number {number} is named twice"
            );
            let position = number
                .checked_sub(16)
                .expect("after the original's 16 sets");
            let wanted = names
                .get(position)
                .unwrap_or_else(|| panic!("{name}: set {number} is past the file"));
            assert_eq!(name.to_lowercase(), *wanted, "set {number}");
        }
        assert_eq!(
            seen.len(),
            names.len(),
            "a ramp of the file has no name in the code"
        );
    }

    #[test]
    fn a_ramp_gives_fifteen_colours() {
        let ron = include_str!("../content/font_colour_ramps.ron");
        for part in ron.split("(name: \"").skip(1) {
            let colours = part
                .split("colours: [")
                .nth(1)
                .and_then(|c| c.split("])").next())
                .unwrap_or("");
            assert_eq!(
                colours.matches('(').count(),
                15,
                "{}",
                part.split('"').next().unwrap_or("")
            );
        }
    }
}
