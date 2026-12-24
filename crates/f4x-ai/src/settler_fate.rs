//! Why a settler's plan failed, for the soak.

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SettlerFate {
    SiteTaken,
    SiteUnusable,
    WayBlocked,
    NoSite,
}

impl SettlerFate {
    pub const ALL: [SettlerFate; 4] = [
        SettlerFate::SiteTaken,
        SettlerFate::SiteUnusable,
        SettlerFate::WayBlocked,
        SettlerFate::NoSite,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SettlerFate::SiteTaken => "site settled by someone else",
            SettlerFate::SiteUnusable => "site not fit for a city",
            SettlerFate::WayBlocked => "way to the site blocked",
            SettlerFate::NoSite => "turns with no suitable site",
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SettlerFates {
    counts: Vec<u32>,
}

impl SettlerFates {
    pub fn note(&mut self, fate: SettlerFate) {
        let i = fate as usize;
        if self.counts.len() <= i {
            self.counts.resize(SettlerFate::ALL.len(), 0);
        }
        self.counts[i] += 1;
    }

    pub fn counts(&self) -> Vec<(&'static str, u32)> {
        SettlerFate::ALL
            .iter()
            .map(|&f| (f.name(), self.counts.get(f as usize).copied().unwrap_or(0)))
            .collect()
    }
}
