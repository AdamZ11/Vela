//! Szövegek normalizálása (kereséshez, azonosításhoz) és a formátumok felirata.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use vela_engine::format::{dsd_name, khz_short};

/// Kisbetűs, ékezet és írásjelek nélküli alak, egyszeres szóközökkel: „Ő  Sarkány” →
/// „o sarkany”, „AC/DC” és „AC-DC” → „acdc”; az „&” „and” lesz („Of Mice & Men” = „Of
/// Mice And Men”). Ezzel azonosít (előadók, albumok) és keres a szerver, ékezet- és
/// írásjel-függetlenül.
pub fn key(s: &str) -> String {
    let folded: String = s
        .replace(['&', '＆'], " and ")
        .nfkd()
        .filter(|c| !is_combining_mark(*c) && (c.is_alphanumeric() || c.is_whitespace()))
        .flat_map(char::to_lowercase)
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Keresőkifejezés → `LIKE` minták szavanként (mindnek illeszkednie kell): „hells bell” →
/// `["%hells%", "%bell%"]`. Üres kifejezésre üres lista.
pub fn like_patterns(query: &str) -> Vec<String> {
    key(query)
        .split(' ')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let escaped = w.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            format!("%{escaped}%")
        })
        .collect()
}

/// Minőségi kategória: ez adja a színt a felületeken (DSD lila, Hi-Res borostyán, CD szürke).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    Cd,
    HiRes,
    Dsd,
}

impl Quality {
    pub fn of(dsd: bool, sample_rate: u32, bits: Option<u32>) -> Self {
        if dsd {
            Self::Dsd
        } else if sample_rate > 48_000 || bits.is_some_and(|b| b > 16) {
            Self::HiRes
        } else {
            Self::Cd
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cd => "cd",
            Self::HiRes => "hires",
            Self::Dsd => "dsd",
        }
    }
}

/// A formátumcímke, ahogy az appok mutatják: „FLAC 24/96”, „DSD128”, „WAV 16/44,1”.
pub fn format_label(codec: &str, sample_rate: u32, bits: Option<u32>, dsd: bool) -> String {
    if dsd {
        return dsd_name(sample_rate);
    }
    match bits {
        Some(b) => format!("{} {b}/{}", codec.to_uppercase(), khz_short(sample_rate)),
        None => format!("{} {}", codec.to_uppercase(), khz_short(sample_rate)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_folds_accents_case_and_spaces() {
        assert_eq!(key("  Ő   Sarkány Árvíztűrő  "), "o sarkany arvizturo");
        assert_eq!(key("AC/DC"), "acdc");
        assert_eq!(key("AC-DC"), "acdc");
        assert_eq!(key("Guns N’ Roses"), "guns n roses");
        assert_eq!(key("Linkin Park ⭐️ - Hybrid Theory"), "linkin park hybrid theory");
        assert_eq!(key("Beyoncé"), "beyonce");
        assert_eq!(key("ﬁve"), "five");
        assert_eq!(key("Of Mice & Men"), key("Of Mice And Men"));
        assert_eq!(key("Earth, Wind&Fire"), "earth wind and fire");
    }

    #[test]
    fn patterns_escape_like_wildcards() {
        assert_eq!(like_patterns("Hells  Béll"), ["%hells%", "%bell%"]);
        assert_eq!(like_patterns("100%_x"), ["%100x%"], "az írásjelek kimaradnak, a LIKE jokerek is");
        assert!(like_patterns("   ").is_empty());
    }

    #[test]
    fn quality_classes() {
        assert_eq!(Quality::of(false, 44_100, Some(16)), Quality::Cd);
        assert_eq!(Quality::of(false, 48_000, Some(16)), Quality::Cd);
        assert_eq!(Quality::of(false, 44_100, Some(24)), Quality::HiRes);
        assert_eq!(Quality::of(false, 96_000, None), Quality::HiRes);
        assert_eq!(Quality::of(true, 5_644_800, None), Quality::Dsd);
        assert!(Quality::Dsd > Quality::HiRes && Quality::HiRes > Quality::Cd);
    }

    #[test]
    fn labels() {
        assert_eq!(format_label("flac", 96_000, Some(24), false), "FLAC 24/96");
        assert_eq!(format_label("wav", 44_100, Some(16), false), "WAV 16/44,1");
        assert_eq!(format_label("dsf", 5_644_800, None, true), "DSD128");
    }
}
