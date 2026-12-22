//! Port of `src/renderer/helpers/youtube-premiere-labels.js`. There is
//! no JavaScript unit test for this module; the tests below cover the
//! table's shape and lookups.
//!
//! How YouTube tells a premiere from a scheduled live stream in lockups,
//! which have no other field for it. Each language has the text of an
//! upcoming premiere, with `{date}` where its date and time go, and the
//! badge of a premiere that is live. A template only keeps the words on
//! the side of the date that do not depend on its format, such as the
//! "AM" or "a.m." after the time. Collected from the lockups of
//! YouTube's channel Videos tabs, requested with each `hl`; to update
//! one, request a channel with an upcoming premiere in that language and
//! copy the metadata part with its date and the thumbnail badge once it
//! is live. Matching lockup text against these labels stays with the
//! caller.

/// One language's premiere labels: the upcoming template, with `{date}`
/// where the date and time go, and the live badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PremiereLabels {
    pub upcoming: &'static str,
    pub live: &'static str,
}

/// The labels by language code, in the source's order. Note the source's
/// Italian live badge spells it with a Cyrillic \u{0400}.
pub const PREMIERE_LABELS: &[(&str, PremiereLabels)] = &[
    (
        "af",
        PremiereLabels {
            upcoming: "Première is op {date}",
            live: "PREMIÈRE",
        },
    ),
    (
        "az",
        PremiereLabels {
            upcoming: "{date} tarixində premyera var",
            live: "Premyera",
        },
    ),
    (
        "id",
        PremiereLabels {
            upcoming: "Tayang perdana pada {date}",
            live: "TAYANG PERDANA",
        },
    ),
    (
        "ms",
        PremiereLabels {
            upcoming: "Tayangan perdana pada {date}",
            live: "TAYANGAN PERDANA",
        },
    ),
    (
        "bs",
        PremiereLabels {
            upcoming: "Premijerno prikazivanje: {date}",
            live: "PREMIJERA",
        },
    ),
    (
        "ca",
        PremiereLabels {
            upcoming: "Estrena el dia {date}",
            live: "ESTRENA",
        },
    ),
    (
        "cs",
        PremiereLabels {
            upcoming: "Premiéra: {date}",
            live: "PREMIÉRA",
        },
    ),
    (
        "da",
        PremiereLabels {
            upcoming: "Premieredato {date}",
            live: "PREMIERE",
        },
    ),
    (
        "de",
        PremiereLabels {
            upcoming: "Premiere am {date}",
            live: "PREMIERE",
        },
    ),
    (
        "et",
        PremiereLabels {
            upcoming: "Avaldatakse {date}",
            live: "ESMAESITUS",
        },
    ),
    (
        "en-IN",
        PremiereLabels {
            upcoming: "Premieres {date}",
            live: "PREMIERE",
        },
    ),
    (
        "en-GB",
        PremiereLabels {
            upcoming: "Premieres {date}",
            live: "PREMIERE",
        },
    ),
    (
        "en",
        PremiereLabels {
            upcoming: "Premieres {date}",
            live: "PREMIERE",
        },
    ),
    (
        "es",
        PremiereLabels {
            upcoming: "Fecha de estreno: {date}",
            live: "ESTRENO",
        },
    ),
    (
        "es-419",
        PremiereLabels {
            upcoming: "Se estrena el {date}",
            live: "ESTRENO",
        },
    ),
    (
        "es-US",
        PremiereLabels {
            upcoming: "Se estrena el {date}",
            live: "ESTRENO",
        },
    ),
    (
        "eu",
        PremiereLabels {
            upcoming: "Egun honetan estreinatuko da: {date}",
            live: "ESTREINALDIA",
        },
    ),
    (
        "fil",
        PremiereLabels {
            upcoming: "Magsisimula sa {date}",
            live: "PREMIERE",
        },
    ),
    (
        "fr",
        PremiereLabels {
            upcoming: "Première le {date}",
            live: "PREMIÈRE",
        },
    ),
    (
        "fr-CA",
        PremiereLabels {
            upcoming: "Première diffusion le {date}",
            live: "PREMIÈRE",
        },
    ),
    (
        "gl",
        PremiereLabels {
            upcoming: "Data da estrea: {date}",
            live: "ESTREA",
        },
    ),
    (
        "hr",
        PremiereLabels {
            upcoming: "Premijera: {date}",
            live: "PREMIJERA",
        },
    ),
    (
        "zu",
        PremiereLabels {
            upcoming: "Iqala ngomhlaka-{date}",
            live: "UMBUKISO WOKUQALA",
        },
    ),
    (
        "is",
        PremiereLabels {
            upcoming: "Frumsýnt {date}",
            live: "FRUMSÝNING",
        },
    ),
    (
        "it",
        PremiereLabels {
            upcoming: "Première: {date}",
            live: "PREMIЀRE",
        },
    ),
    (
        "sw",
        PremiereLabels {
            upcoming: "Itaonyeshwa mara ya kwanza tarehe {date}",
            live: "TOLEO LA KWANZA",
        },
    ),
    (
        "lv",
        PremiereLabels {
            upcoming: "Pirmizrādes datums: {date}",
            live: "PIRMIZRĀDE",
        },
    ),
    (
        "lt",
        PremiereLabels {
            upcoming: "Premjera {date}",
            live: "PREMJERA",
        },
    ),
    (
        "hu",
        PremiereLabels {
            upcoming: "Premier dátuma: {date}",
            live: "PREMIER",
        },
    ),
    (
        "nl",
        PremiereLabels {
            upcoming: "Gaat in première op {date}",
            live: "PREMIÈRE",
        },
    ),
    (
        "no",
        PremiereLabels {
            upcoming: "Premieredato {date}",
            live: "PREMIERE",
        },
    ),
    (
        "uz",
        PremiereLabels {
            upcoming: "Premyera: {date}",
            live: "PREMYERA",
        },
    ),
    (
        "pl",
        PremiereLabels {
            upcoming: "Data premiery: {date}",
            live: "PREMIERA",
        },
    ),
    (
        "pt-PT",
        PremiereLabels {
            upcoming: "Estreia a {date}",
            live: "ESTREIA",
        },
    ),
    (
        "pt",
        PremiereLabels {
            upcoming: "Estreia em {date}",
            live: "ESTREIA",
        },
    ),
    (
        "ro",
        PremiereLabels {
            upcoming: "Premiera are loc pe {date}",
            live: "PREMIERĂ",
        },
    ),
    (
        "sq",
        PremiereLabels {
            upcoming: "Premierë më {date}",
            live: "PREMIERË",
        },
    ),
    (
        "sk",
        PremiereLabels {
            upcoming: "Premiéra {date}",
            live: "PREMIÉRA",
        },
    ),
    (
        "sl",
        PremiereLabels {
            upcoming: "Premiera {date}",
            live: "PREMIERA",
        },
    ),
    (
        "sr-Latn",
        PremiereLabels {
            upcoming: "Premijera: {date}",
            live: "PREMIJERA",
        },
    ),
    (
        "fi",
        PremiereLabels {
            upcoming: "Ensiesitys {date}",
            live: "ENSIESITYS",
        },
    ),
    (
        "sv",
        PremiereLabels {
            upcoming: "Premiär {date}",
            live: "PREMIÄR",
        },
    ),
    (
        "vi",
        PremiereLabels {
            upcoming: "Ngày công chiếu: {date}",
            live: "CÔNG CHIẾU",
        },
    ),
    (
        "tr",
        PremiereLabels {
            upcoming: "{date} tarihinde yayında",
            live: "İLK GÖSTERİM",
        },
    ),
    (
        "be",
        PremiereLabels {
            upcoming: "Прэм’ера адбудзецца {date}",
            live: "ПРЭМ’ЕРА",
        },
    ),
    (
        "bg",
        PremiereLabels {
            upcoming: "Премиера на {date}",
            live: "ПРЕМИЕРА",
        },
    ),
    (
        "ky",
        PremiereLabels {
            upcoming: "Жарыкка чыгуучу күн: {date}",
            live: "БЕТ АЧАР",
        },
    ),
    (
        "kk",
        PremiereLabels {
            upcoming: "{date} күні жарыққа шығады",
            live: "ПРЕМЬЕРА",
        },
    ),
    (
        "mk",
        PremiereLabels {
            upcoming: "Премиера на {date}",
            live: "ПРЕМИЕРА",
        },
    ),
    (
        "mn",
        PremiereLabels {
            upcoming: "Нээлтийн үзвэр {date}",
            live: "НЭЭЛТЭЭ ХИЙЖ БУЙ",
        },
    ),
    (
        "ru",
        PremiereLabels {
            upcoming: "Дата премьеры: {date}",
            live: "ПРЕМЬЕРА",
        },
    ),
    (
        "sr",
        PremiereLabels {
            upcoming: "Премијера: {date}",
            live: "ПРЕМИЈЕРА",
        },
    ),
    (
        "uk",
        PremiereLabels {
            upcoming: "Прем’єра буде {date}",
            live: "ПРЕМ’ЄРА",
        },
    ),
    (
        "el",
        PremiereLabels {
            upcoming: "Πρεμιέρα στις {date}",
            live: "ΠΡΕΜΙΕΡΑ",
        },
    ),
    (
        "hy",
        PremiereLabels {
            upcoming: "Պրեմիերա՝ {date}",
            live: "ՊՐԵՄԻԵՐԱ",
        },
    ),
    (
        "iw",
        PremiereLabels {
            upcoming: "שידור הבכורה בתאריך {date}",
            live: "שידור הבכורה",
        },
    ),
    (
        "ur",
        PremiereLabels {
            upcoming: "پریمیئر {date}",
            live: "پریمیئر",
        },
    ),
    (
        "ar",
        PremiereLabels {
            upcoming: "العرض الأول في {date}",
            live: "عرض أوّل",
        },
    ),
    (
        "fa",
        PremiereLabels {
            upcoming: "در تاریخ {date} اولین نمایش پخش می\u{200c}شود",
            live: "نمایش افتتاحیه",
        },
    ),
    (
        "ne",
        PremiereLabels {
            upcoming: "{date} मा पहिलो पटक प्रदर्शन हुन्छ",
            live: "प्रथम प्रदर्शन",
        },
    ),
    (
        "mr",
        PremiereLabels {
            upcoming: "{date} रोजी सुरू होणारे प्रीमियर",
            live: "प्रीमियर",
        },
    ),
    (
        "hi",
        PremiereLabels {
            upcoming: "{date} को प्रीमियर होगा",
            live: "प्रीमियर",
        },
    ),
    (
        "as",
        PremiereLabels {
            upcoming: "{date} তাৰিখে প্ৰিমিয়াৰ হ’ব",
            live: "প্ৰিমিয়াৰ",
        },
    ),
    (
        "bn",
        PremiereLabels {
            upcoming: "{date} তারিখে প্রিমিয়ার হবে",
            live: "প্রিমিয়ার",
        },
    ),
    (
        "pa",
        PremiereLabels {
            upcoming: "{date} ਨੂੰ ਪ੍ਰੀਮੀਅਰ ਹੋਵੇਗਾ",
            live: "ਪ੍ਰੀਮੀਅਰ",
        },
    ),
    (
        "gu",
        PremiereLabels {
            upcoming: "{date} ના રોજ પ્રીમિયર થશે",
            live: "પ્રિમીયર",
        },
    ),
    (
        "or",
        PremiereLabels {
            upcoming: "{date}ରେ ପ୍ରିମିୟର୍\u{200c} ହେବ",
            live: "ପ୍ରିମିୟର୍",
        },
    ),
    (
        "ta",
        PremiereLabels {
            upcoming: "வெளியீடு: {date}",
            live: "பிரீமியர்",
        },
    ),
    (
        "te",
        PremiereLabels {
            upcoming: "ప్రీమియర్ తేదీ {date}",
            live: "ప్రీమియర్",
        },
    ),
    (
        "kn",
        PremiereLabels {
            upcoming: "{date} ರಂದು ಪ್ರೀಮಿಯರ್ ಆಗಲಿದೆ",
            live: "ಪ್ರೀಮಿಯರ್\u{200c}",
        },
    ),
    (
        "ml",
        PremiereLabels {
            upcoming: "പ്രീമിയറുകൾ {date}",
            live: "പ്രീമിയർ",
        },
    ),
    (
        "si",
        PremiereLabels {
            upcoming: "මංගල දර්ශනය {date}",
            live: "මංගල දර්ශනය",
        },
    ),
    (
        "th",
        PremiereLabels {
            upcoming: "แสดงครั้งแรกเมื่อวันที่ {date}",
            live: "รอบเปิดตัว",
        },
    ),
    (
        "lo",
        PremiereLabels {
            upcoming: "ສາຍເທື່ອທຳອິດ {date}",
            live: "ການສາຍຮອບປະຖົມມະທັດ",
        },
    ),
    (
        "my",
        PremiereLabels {
            upcoming: "{date} တွင် စလွှင့်ပါသည်",
            live: "ပွဲဦးထွက် ထုတ်လွှင့်ချက်",
        },
    ),
    (
        "ka",
        PremiereLabels {
            upcoming: "პრემიერის თარიღი: {date}",
            live: "პრემიერა",
        },
    ),
    (
        "am",
        PremiereLabels {
            upcoming: "ቀዳሚዎች {date}",
            live: "PREMIERE",
        },
    ),
    (
        "km",
        PremiereLabels {
            upcoming: "បញ្ចាំង\u{200b}លើ\u{200b}កដំបូង {date}",
            live: "ការបញ្ចាំងលើកដំបូង",
        },
    ),
    (
        "zh-CN",
        PremiereLabels {
            upcoming: "首播时间：{date}",
            live: "首播",
        },
    ),
    (
        "zh-TW",
        PremiereLabels {
            upcoming: "首播日期：{date}",
            live: "首播",
        },
    ),
    (
        "zh-HK",
        PremiereLabels {
            upcoming: "首播日期：{date}",
            live: "首播",
        },
    ),
    (
        "ja",
        PremiereLabels {
            upcoming: "{date}にプレミア公開",
            live: "プレミア公開",
        },
    ),
    (
        "ko",
        PremiereLabels {
            upcoming: "최초 공개일: {date}",
            live: "Premieres 동영상",
        },
    ),
];

/// The labels for a language code, or `None` when the source record has
/// no entry for it.
pub fn premiere_labels(language: &str) -> Option<PremiereLabels> {
    PREMIERE_LABELS
        .iter()
        .find(|(code, _)| *code == language)
        .map(|(_, labels)| *labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_languages_look_up_their_labels() {
        assert_eq!(
            premiere_labels("en"),
            Some(PremiereLabels {
                upcoming: "Premieres {date}",
                live: "PREMIERE",
            })
        );
        assert_eq!(
            premiere_labels("id"),
            Some(PremiereLabels {
                upcoming: "Tayang perdana pada {date}",
                live: "TAYANG PERDANA",
            })
        );
        // The date can come first in the template.
        assert_eq!(
            premiere_labels("az").map(|labels| labels.upcoming),
            Some("{date} tarixind\u{259} premyera var")
        );
    }

    #[test]
    fn unknown_languages_have_no_labels() {
        assert_eq!(premiere_labels("xx"), None);
        assert_eq!(premiere_labels(""), None);
        // Codes are exact, as record keys are in the source.
        assert_eq!(premiere_labels("EN"), None);
        assert_eq!(premiere_labels("en-US"), None);
    }

    #[test]
    fn every_template_carries_one_date_placeholder() {
        assert_eq!(PREMIERE_LABELS.len(), 83);
        for (language, labels) in PREMIERE_LABELS {
            assert_eq!(
                labels.upcoming.matches("{date}").count(),
                1,
                "{language} upcoming template"
            );
            assert!(!labels.live.is_empty(), "{language} live badge");
        }
    }

    #[test]
    fn language_codes_are_unique() {
        let mut codes: Vec<&str> = PREMIERE_LABELS.iter().map(|(code, _)| *code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), PREMIERE_LABELS.len());
    }

    #[test]
    fn source_spelling_quirks_are_kept() {
        // YouTube's Italian badge uses a Cyrillic \u{0400}, not \u{00c8}.
        let italian = premiere_labels("it").unwrap();
        assert!(italian.live.contains('\u{0400}'));
        assert!(!italian.live.contains('\u{00c8}'));
        // The Persian template keeps its zero-width non-joiner.
        assert!(premiere_labels("fa").unwrap().upcoming.contains('\u{200c}'));
    }
}
