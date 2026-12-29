//! The language of a text without macOS, and the names of languages.
//!
//! Measured on 2026-12-29 with test sentences of Universal Dependencies in 26
//! languages, cut to pieces: of 120 or 300 characters about 1 % got a
//! wrong language, most of them Icelandic, which `whatlang` does not know. `lingua` was wrong more often there and adds about 100 MB.

/// BCP 47 code, ISO 639-3 code as in `whatlang`, and the name for a prompt.
const LANGUAGES: [(&str, &str, &str); 45] = [
    ("af", "afr", "Afrikaans"),
    ("ar", "ara", "Arabic"),
    ("az", "aze", "Azerbaijani"),
    ("be", "bel", "Belarusian"),
    ("bg", "bul", "Bulgarian"),
    ("bn", "ben", "Bengali"),
    ("ca", "cat", "Catalan"),
    ("cs", "ces", "Czech"),
    ("cy", "cym", "Welsh"),
    ("da", "dan", "Danish"),
    ("de", "deu", "German"),
    ("el", "ell", "Greek"),
    ("en", "eng", "English"),
    ("es", "spa", "Spanish"),
    ("et", "est", "Estonian"),
    ("fa", "pes", "Persian"),
    ("fi", "fin", "Finnish"),
    ("fr", "fra", "French"),
    ("he", "heb", "Hebrew"),
    ("hi", "hin", "Hindi"),
    ("hr", "hrv", "Croatian"),
    ("hu", "hun", "Hungarian"),
    ("hy", "hye", "Armenian"),
    ("id", "ind", "Indonesian"),
    ("it", "ita", "Italian"),
    ("ja", "jpn", "Japanese"),
    ("ka", "kat", "Georgian"),
    ("ko", "kor", "Korean"),
    ("lt", "lit", "Lithuanian"),
    ("lv", "lav", "Latvian"),
    ("mk", "mkd", "Macedonian"),
    ("nb", "nob", "Norwegian Bokmål"),
    ("nl", "nld", "Dutch"),
    ("pl", "pol", "Polish"),
    ("pt", "por", "Portuguese"),
    ("ro", "ron", "Romanian"),
    ("ru", "rus", "Russian"),
    ("sk", "slk", "Slovak"),
    ("sl", "slv", "Slovenian"),
    ("sv", "swe", "Swedish"),
    ("th", "tha", "Thai"),
    ("tr", "tur", "Turkish"),
    ("uk", "ukr", "Ukrainian"),
    ("vi", "vie", "Vietnamese"),
    ("zh", "cmn", "Chinese"),
];

/// The English name of a language, by a code such as `nb` or `en-GB`.
pub fn name(code: &str) -> Option<&'static str> {
    let code = code.split('-').next()?;
    LANGUAGES.iter().find(|l| l.0 == code).map(|l| l.2)
}

/// The language of `text`, or `None` when it is not clear.
#[cfg(not(target_os = "macos"))]
pub(crate) fn detect(text: &str) -> Option<String> {
    use whatlang::Lang;
    /// Below this, too many short texts got a wrong language.
    const MIN_LIKELY: f64 = 0.4;

    let found = whatlang::detect(text)?;
    let lang = match found.lang() {
        // Their letters are nearly the same, so their words decide.
        Lang::Nob | Lang::Dan => match norwegian_or_danish(text) {
            Some(lang) => lang,
            None if found.confidence() >= 0.85 => found.lang(),
            None => return None,
        },
        lang if found.confidence() >= MIN_LIKELY => lang,
        _ => return None,
    };
    let code = lang.code();
    LANGUAGES
        .iter()
        .find(|l| l.1 == code)
        .map(|l| l.0.to_owned())
}

/// By common words that only one of them has; `None` when there are too few.
#[cfg(not(target_os = "macos"))]
fn norwegian_or_danish(text: &str) -> Option<whatlang::Lang> {
    const NORWEGIAN: [&str; 35] = [
        "av", "blir", "ble", "blitt", "deg", "etter", "fått", "fram", "gitt", "gjør", "hadde",
        "hei", "henne", "hva", "litt", "meg", "mellom", "mer", "mitt", "mot", "mye", "nå", "noe",
        "noen", "opp", "seg", "sier", "sånn", "takk", "tilbake", "uke", "ut", "uten", "vennlig",
        "vært",
    ];
    const DANISH: [&str; 33] = [
        "af", "blev", "blevet", "bliver", "brug", "dig", "efter", "fået", "gør", "havde", "hej",
        "hende", "hvad", "jer", "lidt", "mellem", "mere", "mig", "mod", "nogen", "noget", "nogle",
        "nu", "op", "sig", "siger", "sådan", "tilbage", "ud", "uden", "uge", "venlig", "været",
    ];
    let (mut norwegian, mut danish) = (0, 0);
    for word in text
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
    {
        let word = word.to_lowercase();
        norwegian += u32::from(NORWEGIAN.contains(&word.as_str()));
        danish += u32::from(DANISH.contains(&word.as_str()));
    }
    if norwegian > 3 * danish {
        Some(whatlang::Lang::Nob)
    } else if danish > 3 * norwegian {
        Some(whatlang::Lang::Dan)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_has_a_name() {
        assert_eq!(name("nb"), Some("Norwegian Bokmål"));
        assert_eq!(name("pt-BR"), Some("Portuguese"));
        assert_eq!(name("xx"), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn danish_is_not_norwegian() {
        let of = |text| detect(text);
        let norwegian = "Hei, møtet er flyttet til torsdag. Gi meg beskjed hvis noe ikke passer, så finner vi ut av det.";
        let danish = "Hej, mødet er flyttet til torsdag. Giv mig besked, hvis noget ikke passer, så finder vi ud af det.";
        assert_eq!(of(norwegian).as_deref(), Some("nb"));
        assert_eq!(of(danish).as_deref(), Some("da"));
        // Too little to tell.
        assert_eq!(of("Ses vi i morgen klokken ti?"), None);
    }
}
