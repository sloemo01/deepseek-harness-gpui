//! The files of `TelegramMessenger/TinyASR` on Hugging Face, pinned to one
//! revision: one recognizer for each group of languages, and two helpers.

/// Revision of the model repository that the digests belong to.
pub const REVISION: &str = "688bb321efd4609a4ff1378647faba0a6ce4e48e";

/// One file, compressed with gzip. `sha256` is its digest as it is downloaded.
#[derive(Debug, PartialEq, Eq)]
pub struct Pack {
    /// Name without `.gz`.
    pub file: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
    /// The languages it recognizes, by their codes.
    pub languages: &'static [&'static str],
}

/// Finds the speech in a recording.
pub const VOICE: Pack = Pack {
    file: "silero_vad.onnx",
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    bytes: 1936861,
    languages: &[],
};

/// Finds out which language is spoken.
pub const LANGUAGE: Pack = Pack {
    file: "tinylid.bin",
    sha256: "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876",
    bytes: 3877996,
    languages: &[],
};

/// The recognizers. A language is in one of them only.
pub const PACKS: &[Pack] = &[
    Pack {
        file: "en-ru-uk.tzf",
        sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
        bytes: 33400935,
        languages: &["en", "ru", "uk"],
    },
    Pack {
        file: "en-es-it-pt.tzf",
        sha256: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
        bytes: 32201841,
        languages: &["es", "it", "pt"],
    },
    Pack {
        file: "fr-de.tzf",
        sha256: "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
        bytes: 32274593,
        languages: &["fr", "de"],
    },
    Pack {
        file: "pl-cs-sk.tzf",
        sha256: "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd",
        bytes: 31813763,
        languages: &["pl", "cs", "sk"],
    },
    Pack {
        file: "nl-sv-no-da-is-af.tzf",
        sha256: "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234",
        bytes: 38278216,
        languages: &["nl", "sv", "no-Bokmål", "no-Nynorsk", "da", "is", "af"],
    },
    Pack {
        file: "ro-sq.tzf",
        sha256: "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91",
        bytes: 36809390,
        languages: &["ro", "sq"],
    },
    Pack {
        file: "hu-fi-et.tzf",
        sha256: "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353",
        bytes: 37774766,
        languages: &["hu", "fi", "et"],
    },
    Pack {
        file: "el.tzf",
        sha256: "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361",
        bytes: 35845004,
        languages: &["el"],
    },
    Pack {
        file: "bg-sr-hr-bs-sl-mk.tzf",
        sha256: "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189",
        bytes: 36792910,
        languages: &["bg", "sr", "sr-Latn", "hr", "bs", "sl", "mk"],
    },
    Pack {
        file: "be.tzf",
        sha256: "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744",
        bytes: 36771925,
        languages: &["be"],
    },
    Pack {
        file: "lt-lv.tzf",
        sha256: "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991",
        bytes: 36807639,
        languages: &["lt", "lv"],
    },
    Pack {
        file: "hi-mr-ur.tzf",
        sha256: "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed",
        bytes: 31845582,
        languages: &["hi", "hi-Deva", "mr", "mr-Deva", "ur"],
    },
    Pack {
        file: "bn.tzf",
        sha256: "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791",
        bytes: 35834382,
        languages: &["bn"],
    },
    Pack {
        file: "gu-bn-pa-si-or-as.tzf",
        sha256: "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d",
        bytes: 38290793,
        languages: &["gu", "pa", "si", "or", "as"],
    },
    Pack {
        file: "ta-te-kn-ml.tzf",
        sha256: "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853",
        bytes: 38749394,
        languages: &["ta", "te", "kn", "ml"],
    },
    Pack {
        file: "zh.tzf",
        sha256: "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59",
        bytes: 37248428,
        languages: &["zh-Hans", "zh-Hant"],
    },
    Pack {
        file: "ja.tzf",
        sha256: "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7",
        bytes: 38764152,
        languages: &["ja", "ja-Hira", "ja-Kana"],
    },
    Pack {
        file: "yue.tzf",
        sha256: "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e",
        bytes: 39728127,
        languages: &["yue"],
    },
    Pack {
        file: "ko.tzf",
        sha256: "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0",
        bytes: 37771646,
        languages: &["ko"],
    },
    Pack {
        file: "ar.tzf",
        sha256: "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3",
        bytes: 31288180,
        languages: &["ar", "ar-EG", "ar-Levantine", "ar-Gulf", "ar-IQ", "ar-MA", "ar-DZ", "ar-TN", "ar-LY", "ar-SD", "ar-YE", "ar-MR"],
    },
    Pack {
        file: "fa.tzf",
        sha256: "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f",
        bytes: 35815690,
        languages: &["fa"],
    },
    Pack {
        file: "am.tzf",
        sha256: "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827",
        bytes: 36730123,
        languages: &["am"],
    },
    Pack {
        file: "ku.tzf",
        sha256: "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8",
        bytes: 36787158,
        languages: &["ku-Kurmanji", "ku-Sorani"],
    },
    Pack {
        file: "he.tzf",
        sha256: "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365",
        bytes: 37799563,
        languages: &["he"],
    },
    Pack {
        file: "id-ms.tzf",
        sha256: "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac",
        bytes: 31307736,
        languages: &["id", "ms"],
    },
    Pack {
        file: "vi.tzf",
        sha256: "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe",
        bytes: 36794068,
        languages: &["vi"],
    },
    Pack {
        file: "th-lo.tzf",
        sha256: "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8",
        bytes: 36804870,
        languages: &["th", "lo"],
    },
    Pack {
        file: "my.tzf",
        sha256: "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce",
        bytes: 35838550,
        languages: &["my"],
    },
    Pack {
        file: "en-km.tzf",
        sha256: "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590",
        bytes: 30127841,
        languages: &["km"],
    },
    Pack {
        file: "tr-az.tzf",
        sha256: "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78",
        bytes: 31313496,
        languages: &["tr", "az"],
    },
    Pack {
        file: "uz.tzf",
        sha256: "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546",
        bytes: 34192838,
        languages: &["uz-Latn", "uz-Latin-Russian", "uz-Cyrl"],
    },
    Pack {
        file: "kk-ky.tzf",
        sha256: "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12",
        bytes: 37766858,
        languages: &["kk", "ky"],
    },
    Pack {
        file: "tg.tzf",
        sha256: "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69",
        bytes: 36742394,
        languages: &["tg"],
    },
    Pack {
        file: "tk.tzf",
        sha256: "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967",
        bytes: 36778359,
        languages: &["tk"],
    },
    Pack {
        file: "mn.tzf",
        sha256: "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295",
        bytes: 36715471,
        languages: &["mn"],
    },
    Pack {
        file: "tt-ba.tzf",
        sha256: "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052",
        bytes: 37754681,
        languages: &["tt", "ba"],
    },
    Pack {
        file: "ka-hy.tzf",
        sha256: "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b",
        bytes: 36813389,
        languages: &["ka", "hy"],
    },
];

/// The languages a menu offers, one code for each. The other codes above are
/// other ways to write one of them, or dialects that its recognizer hears too.
pub const LANGUAGES: &[&str] = &[
    "zh", "en", "ja", "es", "fr", "de", "ru", "pt", "yue", "ko", "zh-Hant", //
    "af", "az", "bs", "cs", "da", "et", "fi", "hr", "hu", "id", "is", "it", "ku", "lt", "lv", "ms", "nl", "no",
    "no-Nynorsk", "pl", "ro", "sk", "sl", "sq", "sr-Latn", "sv", "tk", "tr", "uz", "vi", //
    "ba", "be", "bg", "el", "hy", "ka", "kk", "ky", "mk", "mn", "sr", "tg", "tt", "uk", "uz-Cyrl", //
    "am", "ar", "as", "bn", "fa", "gu", "he", "hi", "km", "kn", "ku-Sorani", "lo", "ml", "mr", "my", "or", "pa", "si",
    "ta", "te", "th", "ur",
];
