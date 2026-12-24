//! The sprite pack: the pictures of a folder (a unit's frames, a spell's) as ordinary PNG sheets
//! (`docs/local-assets.md`).

use std::collections::BTreeMap;

pub const KEYWORD: &str = "f4x-sheet";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub sheet: usize,
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub cell_w: usize,
    pub cell_h: usize,
    pub cols: usize,
    pub pictures: Vec<(String, usize, usize)>,
}

fn be32(b: &[u8]) -> Option<usize> {
    let a: [u8; 4] = b.get(..4)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(a)).ok()
}

fn png_width_and_text(png: &[u8], keyword: &str) -> Result<(usize, Option<String>), String> {
    const SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if !png.starts_with(SIGNATURE) {
        return Err("sheet: not a PNG".to_string());
    }
    let (mut at, mut width, mut text) = (SIGNATURE.len(), None, None);
    while let (Some(len), Some(kind)) = (png.get(at..).and_then(be32), png.get(at + 4..at + 8)) {
        let data = png
            .get(at + 8..at + 8 + len)
            .ok_or("sheet: a chunk ends early")?;
        if kind == b"IHDR" {
            width = be32(data);
        } else if kind == b"tEXt" {
            if let Some(split) = data.iter().position(|&b| b == 0) {
                if &data[..split] == keyword.as_bytes() {
                    text = Some(String::from_utf8_lossy(&data[split + 1..]).into_owned());
                }
            }
        } else if kind == b"IDAT" {
            break;
        }
        at += 12 + len;
    }
    Ok((width.ok_or("sheet: no header")?, text))
}

impl Sheet {
    pub fn parse(png: &[u8]) -> Result<Sheet, String> {
        let (width, text) = png_width_and_text(png, KEYWORD)?;
        let text = text.ok_or("sheet: no picture list")?;
        let mut lines = text.lines();
        let cell = lines
            .next()
            .and_then(|l| l.strip_prefix("cell "))
            .and_then(|l| l.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<usize>().ok()?, h.parse::<usize>().ok()?)))
            .ok_or("sheet: no cell size")?;
        let (cell_w, cell_h) = cell;
        if cell_w == 0 || cell_h == 0 || width < cell_w {
            return Err("sheet: bad cell size".to_string());
        }
        let mut pictures = Vec::new();
        for line in lines {
            let mut f = line.split('\t');
            let (Some(name), Some(w), Some(h)) = (f.next(), f.next(), f.next()) else {
                return Err(format!("sheet: bad line {line:?}"));
            };
            let size = |s: &str| {
                s.parse::<usize>()
                    .map_err(|_| format!("sheet: bad size {s:?}"))
            };
            let (w, h) = (size(w)?, size(h)?);
            if w > cell_w || h > cell_h {
                return Err(format!("sheet: {name} is bigger than its cell"));
            }
            pictures.push((name.to_string(), w, h));
        }
        Ok(Sheet {
            cell_w,
            cell_h,
            cols: width / cell_w,
            pictures,
        })
    }

    pub fn rect(&self, index: usize) -> Option<(usize, usize, usize, usize)> {
        let (_, w, h) = self.pictures.get(index)?;
        let x = index % self.cols * self.cell_w;
        let y = index / self.cols * self.cell_h;
        Some((x, y, *w, *h))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pack {
    pub sheets: Vec<Sheet>,
    names: BTreeMap<String, (usize, usize)>,
}

impl Pack {
    pub fn new(sheets: Vec<Sheet>) -> Pack {
        let mut names = BTreeMap::new();
        for (s, sheet) in sheets.iter().enumerate() {
            for (i, (name, _, _)) in sheet.pictures.iter().enumerate() {
                names.insert(name.clone(), (s, i));
            }
        }
        Pack { sheets, names }
    }

    pub fn frame(&self, name: &str) -> Option<Frame> {
        let &(sheet, index) = self.names.get(name)?;
        let (x, y, w, h) = self.sheets.get(sheet)?.rect(index)?;
        Some(Frame { sheet, x, y, w, h })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.keys().map(String::as_str)
    }
}

pub fn sheet_text(cell_w: usize, cell_h: usize, pictures: &[(String, usize, usize)]) -> String {
    let mut text = format!("cell {cell_w}x{cell_h}");
    for (name, w, h) in pictures {
        text.push_str(&format!("\n{name}\t{w}\t{h}"));
    }
    text
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    pub fn fake_png(width: u32, text: Option<&str>) -> Vec<u8> {
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(kind);
            out.extend_from_slice(data);
            out.extend_from_slice(&[0; 4]);
        };
        let mut header = width.to_be_bytes().to_vec();
        header.extend_from_slice(&[0; 9]);
        chunk(b"IHDR", &header);
        if let Some(text) = text {
            let mut data = KEYWORD.as_bytes().to_vec();
            data.push(0);
            data.extend_from_slice(text.as_bytes());
            chunk(b"tEXt", &data);
        }
        chunk(b"IDAT", &[]);
        out
    }

    #[test]
    fn offsets_follow_the_grid_and_names_find_their_cell() -> TestResult {
        let pictures = vec![
            ("a.png".to_string(), 10, 8),
            ("b.png".to_string(), 12, 6),
            ("c.png".to_string(), 3, 3),
        ];
        let png = fake_png(24, Some(&sheet_text(12, 8, &pictures)));
        let sheet = Sheet::parse(&png)?;
        assert_eq!(sheet.cols, 2);
        assert_eq!(sheet.pictures, pictures);
        let pack = Pack::new(vec![sheet]);
        let f = |n: &str| pack.frame(n).map(|f| (f.x, f.y, f.w, f.h));
        assert_eq!(f("a.png"), Some((0, 0, 10, 8)));
        assert_eq!(f("b.png"), Some((12, 0, 12, 6)));
        assert_eq!(f("c.png"), Some((0, 8, 3, 3)));
        assert_eq!(f("d.png"), None);
        assert_eq!(pack.names().count(), 3);
        Ok(())
    }

    #[test]
    fn a_sheet_without_its_list_or_with_a_bad_one_is_refused() {
        assert!(Sheet::parse(b"not a png").is_err());
        assert!(Sheet::parse(&fake_png(24, None)).is_err());
        assert!(Sheet::parse(&fake_png(24, Some("cell 0x8\na.png\t1\t1"))).is_err());
        assert!(Sheet::parse(&fake_png(24, Some("cell 12x8\na.png\t13\t1"))).is_err());
        assert!(Sheet::parse(&fake_png(24, Some("cell 12x8\na.png\tx\t1"))).is_err());
        assert!(Sheet::parse(&fake_png(4, Some("cell 12x8"))).is_err());
        let whole = fake_png(24, Some("cell 12x8\na.png\t1\t1"));
        for cut in 0..whole.len() - 16 {
            assert!(Sheet::parse(&whole[..cut]).is_err(), "cut at {cut}");
        }
    }
}
