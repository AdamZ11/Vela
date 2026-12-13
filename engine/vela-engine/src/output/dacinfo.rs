//! A DAC-adatlap sorai (címke és érték, magyarul): a Windows- és az Android-oldal is ezekkel
//! írja le, mit tud a kimenet.

/// Egy sor az adatlapon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoRow {
    pub label: String,
    pub value: String,
}

pub fn row(label: &str, value: impl Into<String>) -> InfoRow {
    InfoRow { label: label.to_owned(), value: value.into() }
}

/// Mintavétel kHz-ben, magyar tizedesvesszővel („44,1”, „48”, „352,8”).
pub fn khz(rate: u32) -> String {
    let whole = rate / 1000;
    let tenth = (rate % 1000 + 50) / 100;
    match tenth {
        0 => whole.to_string(),
        10 => (whole + 1).to_string(),
        t => format!("{whole},{t}"),
    }
}

/// A mintavételek egy sorban, növekvő rendben, ismétlés nélkül („44,1 · 48 · 96 kHz”).
pub fn rates(list: &[u32]) -> String {
    let mut v = list.to_vec();
    v.sort_unstable();
    v.dedup();
    if v.is_empty() {
        return "nincs adat".into();
    }
    format!("{} kHz", v.iter().map(|&r| khz(r)).collect::<Vec<_>>().join(" · "))
}

/// A bitmélységek („16 · 24 · 32 bit”).
pub fn bits(list: &[u16]) -> String {
    let mut v = list.to_vec();
    v.sort_unstable();
    v.dedup();
    format!("{} bit", v.iter().map(ToString::to_string).collect::<Vec<_>>().join(" · "))
}

/// Mely DSD-szintek mennek DoP-pal (a DoP mintavétele a DSD-ráta tizenhatoda, 24 biten).
pub fn dop_levels(pcm_rates: &[u32]) -> Option<String> {
    let levels: Vec<&str> = [(176_400, "DSD64"), (352_800, "DSD128"), (705_600, "DSD256"), (1_411_200, "DSD512")]
        .into_iter()
        .filter(|(r, _)| pcm_rates.contains(r))
        .map(|(_, n)| n)
        .collect();
    (!levels.is_empty()).then(|| format!("DoP-pal: {}", levels.join(", ")))
}

/// dB 1/256-os egységből („−127,0 dB”).
pub fn db(v: i16) -> String {
    let x = f64::from(v) / 256.0;
    let s = format!("{:.1}", x.abs()).replace('.', ",");
    if x < -0.05 { format!("−{s} dB") } else { format!("{s} dB") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rates_and_levels() {
        assert_eq!(khz(44_100), "44,1");
        assert_eq!(khz(48_000), "48");
        assert_eq!(khz(352_800), "352,8");
        assert_eq!(khz(1_411_200), "1411,2");
        assert_eq!(rates(&[96_000, 44_100, 48_000, 44_100]), "44,1 · 48 · 96 kHz");
        assert_eq!(rates(&[]), "nincs adat");
        assert_eq!(bits(&[32, 16, 32]), "16 · 32 bit");
        assert_eq!(dop_levels(&[44_100, 176_400, 352_800]).as_deref(), Some("DoP-pal: DSD64, DSD128"));
        assert_eq!(dop_levels(&[44_100, 96_000]), None);
        assert_eq!(db(-127 * 256), "−127,0 dB");
        assert_eq!(db(0), "0,0 dB");
        assert_eq!(db(-20 * 256 - 128), "−20,5 dB");
    }
}
