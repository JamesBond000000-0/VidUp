//! Candidate BCP47 cultures for the video/description language pickers
//! and the settings video-languages filter.
//!
//! ## Provenance
//!
//! Embedded, offline-generated snapshot. Source: PowerShell 7.6.11 on
//! .NET (Windows 11 Home, Microsoft Windows NT 10.0.26300.0; this
//! machine), generated 2026-12-11:
//!
//! ```powershell
//! [System.Globalization.CultureInfo]::GetCultures(
//!     [System.Globalization.CultureTypes]::SpecificCultures)
//!     | Sort-Object Name
//!     | ForEach-Object { @{ name = $_.Name; english_name = $_.EnglishName } }
//! ```
//!
//! `name` / `english_name` pairs come straight from
//! `CultureInfo.Name` / `CultureInfo.EnglishName`; no invented
//! entries, no runtime network or OS locale calls, no `icu_locid`
//! (not vendored on this machine, no network-fetched dependency).
//! This matches the C# originals `Cultures.AllCultureInfos`
//! (VidUp.Business/Cultures.cs) and `CulturesSource.AllCultureInfos`
//! (VidUp.UI/Definitions/CulturesSource.cs), which populate from
//! `CultureInfo.GetCultures(CultureTypes.SpecificCultures)` sorted by
//! `Name`; English names are `CultureInfo.EnglishName`.
//!
//! 605 entries (this machine's .NET culture data; Windows/.NET
//! versions ship different culture sets, so this snapshot may differ
//! from a runtime `CultureInfo.GetCultures` enumeration on other
//! machines; documented limitation per ledger ruling). BCP47-style
//! names as emitted by .NET; region-specific entries only (no neutral
//! cultures), mirroring `CultureTypes.SpecificCultures`.
//!
//! Search/selection semantics mirror
//! `SettingsViewModel.refreshObservableCultureInfoViewmodels`
//! (VidUp.UI/ViewModels/SettingsViewModel.cs): selected items (name in
//! `video_languages_filter`) are always listed first; the remaining
//! list is filtered by case-insensitive substring match on
//! `name`/`english_name`; an empty/absent filter matches everything.

use crate::dto::CultureView;

/// One embedded culture candidate: BCP47 `name` + English display
/// name, both verbatim from .NET `CultureInfo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CultureEntry {
    pub name: &'static str,
    pub english_name: &'static str,
}

/// All embedded candidates, sorted by `name`. Static; no runtime
/// locale lookups.
pub const CULTURES: &[CultureEntry] = &[
    CultureEntry {
        name: "aa-DJ",
        english_name: "Afar (Djibouti)",
    },
    CultureEntry {
        name: "aa-ER",
        english_name: "Afar (Eritrea)",
    },
    CultureEntry {
        name: "aa-ET",
        english_name: "Afar (Ethiopia)",
    },
    CultureEntry {
        name: "af-NA",
        english_name: "Afrikaans (Namibia)",
    },
    CultureEntry {
        name: "af-ZA",
        english_name: "Afrikaans (South Africa)",
    },
    CultureEntry {
        name: "agq-CM",
        english_name: "Aghem (Cameroon)",
    },
    CultureEntry {
        name: "ak-GH",
        english_name: "Akan (Ghana)",
    },
    CultureEntry {
        name: "am-ET",
        english_name: "Amharic (Ethiopia)",
    },
    CultureEntry {
        name: "ar-001",
        english_name: "Arabic (world)",
    },
    CultureEntry {
        name: "ar-AE",
        english_name: "Arabic (United Arab Emirates)",
    },
    CultureEntry {
        name: "ar-BH",
        english_name: "Arabic (Bahrain)",
    },
    CultureEntry {
        name: "ar-DJ",
        english_name: "Arabic (Djibouti)",
    },
    CultureEntry {
        name: "ar-DZ",
        english_name: "Arabic (Algeria)",
    },
    CultureEntry {
        name: "ar-EG",
        english_name: "Arabic (Egypt)",
    },
    CultureEntry {
        name: "ar-ER",
        english_name: "Arabic (Eritrea)",
    },
    CultureEntry {
        name: "ar-IL",
        english_name: "Arabic (Israel)",
    },
    CultureEntry {
        name: "ar-IQ",
        english_name: "Arabic (Iraq)",
    },
    CultureEntry {
        name: "ar-JO",
        english_name: "Arabic (Jordan)",
    },
    CultureEntry {
        name: "ar-KM",
        english_name: "Arabic (Comoros)",
    },
    CultureEntry {
        name: "ar-KW",
        english_name: "Arabic (Kuwait)",
    },
    CultureEntry {
        name: "ar-LB",
        english_name: "Arabic (Lebanon)",
    },
    CultureEntry {
        name: "ar-LY",
        english_name: "Arabic (Libya)",
    },
    CultureEntry {
        name: "ar-MA",
        english_name: "Arabic (Morocco)",
    },
    CultureEntry {
        name: "ar-MR",
        english_name: "Arabic (Mauritania)",
    },
    CultureEntry {
        name: "ar-OM",
        english_name: "Arabic (Oman)",
    },
    CultureEntry {
        name: "ar-PS",
        english_name: "Arabic (Palestinian Authority)",
    },
    CultureEntry {
        name: "ar-QA",
        english_name: "Arabic (Qatar)",
    },
    CultureEntry {
        name: "ar-SA",
        english_name: "Arabic (Saudi Arabia)",
    },
    CultureEntry {
        name: "ar-SD",
        english_name: "Arabic (Sudan)",
    },
    CultureEntry {
        name: "ar-SO",
        english_name: "Arabic (Somalia)",
    },
    CultureEntry {
        name: "ar-SS",
        english_name: "Arabic (South Sudan)",
    },
    CultureEntry {
        name: "ar-SY",
        english_name: "Arabic (Syria)",
    },
    CultureEntry {
        name: "ar-TD",
        english_name: "Arabic (Chad)",
    },
    CultureEntry {
        name: "ar-TN",
        english_name: "Arabic (Tunisia)",
    },
    CultureEntry {
        name: "ar-YE",
        english_name: "Arabic (Yemen)",
    },
    CultureEntry {
        name: "arn-CL",
        english_name: "Mapuche (Chile)",
    },
    CultureEntry {
        name: "as-IN",
        english_name: "Assamese (India)",
    },
    CultureEntry {
        name: "asa-TZ",
        english_name: "Asu (Tanzania)",
    },
    CultureEntry {
        name: "ast-ES",
        english_name: "Asturian (Spain)",
    },
    CultureEntry {
        name: "az-Cyrl-AZ",
        english_name: "Azerbaijani (Cyrillic, Azerbaijan)",
    },
    CultureEntry {
        name: "az-Latn-AZ",
        english_name: "Azerbaijani (Latin, Azerbaijan)",
    },
    CultureEntry {
        name: "ba-RU",
        english_name: "Bashkir (Russia)",
    },
    CultureEntry {
        name: "bas-CM",
        english_name: "Basaa (Cameroon)",
    },
    CultureEntry {
        name: "be-BY",
        english_name: "Belarusian (Belarus)",
    },
    CultureEntry {
        name: "bem-ZM",
        english_name: "Bemba (Zambia)",
    },
    CultureEntry {
        name: "bez-TZ",
        english_name: "Bena (Tanzania)",
    },
    CultureEntry {
        name: "bg-BG",
        english_name: "Bulgarian (Bulgaria)",
    },
    CultureEntry {
        name: "bgc-IN",
        english_name: "Haryanvi (India)",
    },
    CultureEntry {
        name: "bho-IN",
        english_name: "Bhojpuri (India)",
    },
    CultureEntry {
        name: "bin-NG",
        english_name: "Edo (Nigeria)",
    },
    CultureEntry {
        name: "bm-ML",
        english_name: "Bamanankan (Mali)",
    },
    CultureEntry {
        name: "bn-BD",
        english_name: "Bangla (Bangladesh)",
    },
    CultureEntry {
        name: "bn-IN",
        english_name: "Bangla (India)",
    },
    CultureEntry {
        name: "bo-CN",
        english_name: "Tibetan (China)",
    },
    CultureEntry {
        name: "bo-IN",
        english_name: "Tibetan (India)",
    },
    CultureEntry {
        name: "br-FR",
        english_name: "Breton (France)",
    },
    CultureEntry {
        name: "brx-IN",
        english_name: "Bodo (India)",
    },
    CultureEntry {
        name: "bs-Cyrl-BA",
        english_name: "Bosnian (Cyrillic, Bosnia & Herzegovina)",
    },
    CultureEntry {
        name: "bs-Latn-BA",
        english_name: "Bosnian (Latin, Bosnia & Herzegovina)",
    },
    CultureEntry {
        name: "byn-ER",
        english_name: "Blin (Eritrea)",
    },
    CultureEntry {
        name: "ca-AD",
        english_name: "Catalan (Andorra)",
    },
    CultureEntry {
        name: "ca-ES",
        english_name: "Catalan (Spain)",
    },
    CultureEntry {
        name: "ca-FR",
        english_name: "Catalan (France)",
    },
    CultureEntry {
        name: "ca-IT",
        english_name: "Catalan (Italy)",
    },
    CultureEntry {
        name: "ccp-BD",
        english_name: "Chakma (Bangladesh)",
    },
    CultureEntry {
        name: "ccp-IN",
        english_name: "Chakma (India)",
    },
    CultureEntry {
        name: "ce-RU",
        english_name: "Chechen (Russia)",
    },
    CultureEntry {
        name: "ceb-PH",
        english_name: "Cebuano (Philippines)",
    },
    CultureEntry {
        name: "cgg-UG",
        english_name: "Chiga (Uganda)",
    },
    CultureEntry {
        name: "chr-US",
        english_name: "Cherokee (United States)",
    },
    CultureEntry {
        name: "ckb-IQ",
        english_name: "Central Kurdish (Iraq)",
    },
    CultureEntry {
        name: "ckb-IR",
        english_name: "Central Kurdish (Iran)",
    },
    CultureEntry {
        name: "co-FR",
        english_name: "Corsican (France)",
    },
    CultureEntry {
        name: "cs-CZ",
        english_name: "Czech (Czechia)",
    },
    CultureEntry {
        name: "cu-RU",
        english_name: "Church Slavic (Russia)",
    },
    CultureEntry {
        name: "cv-RU",
        english_name: "Chuvash (Russia)",
    },
    CultureEntry {
        name: "cy-GB",
        english_name: "Welsh (United Kingdom)",
    },
    CultureEntry {
        name: "da-DK",
        english_name: "Danish (Denmark)",
    },
    CultureEntry {
        name: "da-GL",
        english_name: "Danish (Greenland)",
    },
    CultureEntry {
        name: "dav-KE",
        english_name: "Taita (Kenya)",
    },
    CultureEntry {
        name: "de-AT",
        english_name: "German (Austria)",
    },
    CultureEntry {
        name: "de-BE",
        english_name: "German (Belgium)",
    },
    CultureEntry {
        name: "de-CH",
        english_name: "German (Switzerland)",
    },
    CultureEntry {
        name: "de-DE",
        english_name: "German (Germany)",
    },
    CultureEntry {
        name: "de-IT",
        english_name: "German (Italy)",
    },
    CultureEntry {
        name: "de-LI",
        english_name: "German (Liechtenstein)",
    },
    CultureEntry {
        name: "de-LU",
        english_name: "German (Luxembourg)",
    },
    CultureEntry {
        name: "dje-NE",
        english_name: "Zarma (Niger)",
    },
    CultureEntry {
        name: "doi-IN",
        english_name: "Dogri (India)",
    },
    CultureEntry {
        name: "dsb-DE",
        english_name: "Lower Sorbian (Germany)",
    },
    CultureEntry {
        name: "dua-CM",
        english_name: "Duala (Cameroon)",
    },
    CultureEntry {
        name: "dv-MV",
        english_name: "Divehi (Maldives)",
    },
    CultureEntry {
        name: "dyo-SN",
        english_name: "Jola-Fonyi (Senegal)",
    },
    CultureEntry {
        name: "dz-BT",
        english_name: "Dzongkha (Bhutan)",
    },
    CultureEntry {
        name: "ebu-KE",
        english_name: "Embu (Kenya)",
    },
    CultureEntry {
        name: "ee-GH",
        english_name: "Ewe (Ghana)",
    },
    CultureEntry {
        name: "ee-TG",
        english_name: "Ewe (Togo)",
    },
    CultureEntry {
        name: "el-CY",
        english_name: "Greek (Cyprus)",
    },
    CultureEntry {
        name: "el-GR",
        english_name: "Greek (Greece)",
    },
    CultureEntry {
        name: "en-001",
        english_name: "English (world)",
    },
    CultureEntry {
        name: "en-029",
        english_name: "English (Caribbean)",
    },
    CultureEntry {
        name: "en-150",
        english_name: "English (Europe)",
    },
    CultureEntry {
        name: "en-AE",
        english_name: "English (United Arab Emirates)",
    },
    CultureEntry {
        name: "en-AG",
        english_name: "English (Antigua & Barbuda)",
    },
    CultureEntry {
        name: "en-AI",
        english_name: "English (Anguilla)",
    },
    CultureEntry {
        name: "en-AS",
        english_name: "English (American Samoa)",
    },
    CultureEntry {
        name: "en-AT",
        english_name: "English (Austria)",
    },
    CultureEntry {
        name: "en-AU",
        english_name: "English (Australia)",
    },
    CultureEntry {
        name: "en-BB",
        english_name: "English (Barbados)",
    },
    CultureEntry {
        name: "en-BE",
        english_name: "English (Belgium)",
    },
    CultureEntry {
        name: "en-BI",
        english_name: "English (Burundi)",
    },
    CultureEntry {
        name: "en-BM",
        english_name: "English (Bermuda)",
    },
    CultureEntry {
        name: "en-BS",
        english_name: "English (Bahamas)",
    },
    CultureEntry {
        name: "en-BW",
        english_name: "English (Botswana)",
    },
    CultureEntry {
        name: "en-BZ",
        english_name: "English (Belize)",
    },
    CultureEntry {
        name: "en-CA",
        english_name: "English (Canada)",
    },
    CultureEntry {
        name: "en-CC",
        english_name: "English (Cocos [Keeling] Islands)",
    },
    CultureEntry {
        name: "en-CH",
        english_name: "English (Switzerland)",
    },
    CultureEntry {
        name: "en-CK",
        english_name: "English (Cook Islands)",
    },
    CultureEntry {
        name: "en-CM",
        english_name: "English (Cameroon)",
    },
    CultureEntry {
        name: "en-CX",
        english_name: "English (Christmas Island)",
    },
    CultureEntry {
        name: "en-CY",
        english_name: "English (Cyprus)",
    },
    CultureEntry {
        name: "en-DE",
        english_name: "English (Germany)",
    },
    CultureEntry {
        name: "en-DK",
        english_name: "English (Denmark)",
    },
    CultureEntry {
        name: "en-DM",
        english_name: "English (Dominica)",
    },
    CultureEntry {
        name: "en-ER",
        english_name: "English (Eritrea)",
    },
    CultureEntry {
        name: "en-FI",
        english_name: "English (Finland)",
    },
    CultureEntry {
        name: "en-FJ",
        english_name: "English (Fiji)",
    },
    CultureEntry {
        name: "en-FK",
        english_name: "English (Falkland Islands)",
    },
    CultureEntry {
        name: "en-FM",
        english_name: "English (Micronesia)",
    },
    CultureEntry {
        name: "en-GB",
        english_name: "English (United Kingdom)",
    },
    CultureEntry {
        name: "en-GD",
        english_name: "English (Grenada)",
    },
    CultureEntry {
        name: "en-GG",
        english_name: "English (Guernsey)",
    },
    CultureEntry {
        name: "en-GH",
        english_name: "English (Ghana)",
    },
    CultureEntry {
        name: "en-GI",
        english_name: "English (Gibraltar)",
    },
    CultureEntry {
        name: "en-GM",
        english_name: "English (Gambia)",
    },
    CultureEntry {
        name: "en-GU",
        english_name: "English (Guam)",
    },
    CultureEntry {
        name: "en-GY",
        english_name: "English (Guyana)",
    },
    CultureEntry {
        name: "en-HK",
        english_name: "English (Hong Kong SAR)",
    },
    CultureEntry {
        name: "en-ID",
        english_name: "English (Indonesia)",
    },
    CultureEntry {
        name: "en-IE",
        english_name: "English (Ireland)",
    },
    CultureEntry {
        name: "en-IL",
        english_name: "English (Israel)",
    },
    CultureEntry {
        name: "en-IM",
        english_name: "English (Isle of Man)",
    },
    CultureEntry {
        name: "en-IN",
        english_name: "English (India)",
    },
    CultureEntry {
        name: "en-IO",
        english_name: "English (British Indian Ocean Territory)",
    },
    CultureEntry {
        name: "en-JE",
        english_name: "English (Jersey)",
    },
    CultureEntry {
        name: "en-JM",
        english_name: "English (Jamaica)",
    },
    CultureEntry {
        name: "en-KE",
        english_name: "English (Kenya)",
    },
    CultureEntry {
        name: "en-KI",
        english_name: "English (Kiribati)",
    },
    CultureEntry {
        name: "en-KN",
        english_name: "English (St. Kitts & Nevis)",
    },
    CultureEntry {
        name: "en-KY",
        english_name: "English (Cayman Islands)",
    },
    CultureEntry {
        name: "en-LC",
        english_name: "English (St. Lucia)",
    },
    CultureEntry {
        name: "en-LR",
        english_name: "English (Liberia)",
    },
    CultureEntry {
        name: "en-LS",
        english_name: "English (Lesotho)",
    },
    CultureEntry {
        name: "en-MG",
        english_name: "English (Madagascar)",
    },
    CultureEntry {
        name: "en-MH",
        english_name: "English (Marshall Islands)",
    },
    CultureEntry {
        name: "en-MO",
        english_name: "English (Macao SAR)",
    },
    CultureEntry {
        name: "en-MP",
        english_name: "English (Northern Mariana Islands)",
    },
    CultureEntry {
        name: "en-MS",
        english_name: "English (Montserrat)",
    },
    CultureEntry {
        name: "en-MT",
        english_name: "English (Malta)",
    },
    CultureEntry {
        name: "en-MU",
        english_name: "English (Mauritius)",
    },
    CultureEntry {
        name: "en-MV",
        english_name: "English (Maldives)",
    },
    CultureEntry {
        name: "en-MW",
        english_name: "English (Malawi)",
    },
    CultureEntry {
        name: "en-MY",
        english_name: "English (Malaysia)",
    },
    CultureEntry {
        name: "en-NA",
        english_name: "English (Namibia)",
    },
    CultureEntry {
        name: "en-NF",
        english_name: "English (Norfolk Island)",
    },
    CultureEntry {
        name: "en-NG",
        english_name: "English (Nigeria)",
    },
    CultureEntry {
        name: "en-NL",
        english_name: "English (Netherlands)",
    },
    CultureEntry {
        name: "en-NR",
        english_name: "English (Nauru)",
    },
    CultureEntry {
        name: "en-NU",
        english_name: "English (Niue)",
    },
    CultureEntry {
        name: "en-NZ",
        english_name: "English (New Zealand)",
    },
    CultureEntry {
        name: "en-PG",
        english_name: "English (Papua New Guinea)",
    },
    CultureEntry {
        name: "en-PH",
        english_name: "English (Philippines)",
    },
    CultureEntry {
        name: "en-PK",
        english_name: "English (Pakistan)",
    },
    CultureEntry {
        name: "en-PN",
        english_name: "English (Pitcairn Islands)",
    },
    CultureEntry {
        name: "en-PR",
        english_name: "English (Puerto Rico)",
    },
    CultureEntry {
        name: "en-PW",
        english_name: "English (Palau)",
    },
    CultureEntry {
        name: "en-RW",
        english_name: "English (Rwanda)",
    },
    CultureEntry {
        name: "en-SB",
        english_name: "English (Solomon Islands)",
    },
    CultureEntry {
        name: "en-SC",
        english_name: "English (Seychelles)",
    },
    CultureEntry {
        name: "en-SD",
        english_name: "English (Sudan)",
    },
    CultureEntry {
        name: "en-SE",
        english_name: "English (Sweden)",
    },
    CultureEntry {
        name: "en-SG",
        english_name: "English (Singapore)",
    },
    CultureEntry {
        name: "en-SH",
        english_name: "English (St Helena, Ascension, Tristan da Cunha)",
    },
    CultureEntry {
        name: "en-SI",
        english_name: "English (Slovenia)",
    },
    CultureEntry {
        name: "en-SL",
        english_name: "English (Sierra Leone)",
    },
    CultureEntry {
        name: "en-SS",
        english_name: "English (South Sudan)",
    },
    CultureEntry {
        name: "en-SX",
        english_name: "English (Sint Maarten)",
    },
    CultureEntry {
        name: "en-SZ",
        english_name: "English (Eswatini)",
    },
    CultureEntry {
        name: "en-TC",
        english_name: "English (Turks & Caicos Islands)",
    },
    CultureEntry {
        name: "en-TK",
        english_name: "English (Tokelau)",
    },
    CultureEntry {
        name: "en-TO",
        english_name: "English (Tonga)",
    },
    CultureEntry {
        name: "en-TT",
        english_name: "English (Trinidad & Tobago)",
    },
    CultureEntry {
        name: "en-TV",
        english_name: "English (Tuvalu)",
    },
    CultureEntry {
        name: "en-TZ",
        english_name: "English (Tanzania)",
    },
    CultureEntry {
        name: "en-UG",
        english_name: "English (Uganda)",
    },
    CultureEntry {
        name: "en-UM",
        english_name: "English (U.S. Outlying Islands)",
    },
    CultureEntry {
        name: "en-US",
        english_name: "English (United States)",
    },
    CultureEntry {
        name: "en-US-POSIX",
        english_name: "English (United States, Computer)",
    },
    CultureEntry {
        name: "en-VC",
        english_name: "English (St. Vincent & Grenadines)",
    },
    CultureEntry {
        name: "en-VG",
        english_name: "English (British Virgin Islands)",
    },
    CultureEntry {
        name: "en-VI",
        english_name: "English (U.S. Virgin Islands)",
    },
    CultureEntry {
        name: "en-VU",
        english_name: "English (Vanuatu)",
    },
    CultureEntry {
        name: "en-WS",
        english_name: "English (Samoa)",
    },
    CultureEntry {
        name: "en-ZA",
        english_name: "English (South Africa)",
    },
    CultureEntry {
        name: "en-ZM",
        english_name: "English (Zambia)",
    },
    CultureEntry {
        name: "en-ZW",
        english_name: "English (Zimbabwe)",
    },
    CultureEntry {
        name: "eo-001",
        english_name: "Esperanto (world)",
    },
    CultureEntry {
        name: "es-419",
        english_name: "Spanish (Latin America)",
    },
    CultureEntry {
        name: "es-AR",
        english_name: "Spanish (Argentina)",
    },
    CultureEntry {
        name: "es-BO",
        english_name: "Spanish (Bolivia)",
    },
    CultureEntry {
        name: "es-BR",
        english_name: "Spanish (Brazil)",
    },
    CultureEntry {
        name: "es-BZ",
        english_name: "Spanish (Belize)",
    },
    CultureEntry {
        name: "es-CL",
        english_name: "Spanish (Chile)",
    },
    CultureEntry {
        name: "es-CO",
        english_name: "Spanish (Colombia)",
    },
    CultureEntry {
        name: "es-CR",
        english_name: "Spanish (Costa Rica)",
    },
    CultureEntry {
        name: "es-CU",
        english_name: "Spanish (Cuba)",
    },
    CultureEntry {
        name: "es-DO",
        english_name: "Spanish (Dominican Republic)",
    },
    CultureEntry {
        name: "es-EC",
        english_name: "Spanish (Ecuador)",
    },
    CultureEntry {
        name: "es-ES",
        english_name: "Spanish (Spain)",
    },
    CultureEntry {
        name: "es-GQ",
        english_name: "Spanish (Equatorial Guinea)",
    },
    CultureEntry {
        name: "es-GT",
        english_name: "Spanish (Guatemala)",
    },
    CultureEntry {
        name: "es-HN",
        english_name: "Spanish (Honduras)",
    },
    CultureEntry {
        name: "es-MX",
        english_name: "Spanish (Mexico)",
    },
    CultureEntry {
        name: "es-NI",
        english_name: "Spanish (Nicaragua)",
    },
    CultureEntry {
        name: "es-PA",
        english_name: "Spanish (Panama)",
    },
    CultureEntry {
        name: "es-PE",
        english_name: "Spanish (Peru)",
    },
    CultureEntry {
        name: "es-PH",
        english_name: "Spanish (Philippines)",
    },
    CultureEntry {
        name: "es-PR",
        english_name: "Spanish (Puerto Rico)",
    },
    CultureEntry {
        name: "es-PY",
        english_name: "Spanish (Paraguay)",
    },
    CultureEntry {
        name: "es-SV",
        english_name: "Spanish (El Salvador)",
    },
    CultureEntry {
        name: "es-US",
        english_name: "Spanish (United States)",
    },
    CultureEntry {
        name: "es-UY",
        english_name: "Spanish (Uruguay)",
    },
    CultureEntry {
        name: "es-VE",
        english_name: "Spanish (Venezuela)",
    },
    CultureEntry {
        name: "et-EE",
        english_name: "Estonian (Estonia)",
    },
    CultureEntry {
        name: "eu-ES",
        english_name: "Basque (Spain)",
    },
    CultureEntry {
        name: "ewo-CM",
        english_name: "Ewondo (Cameroon)",
    },
    CultureEntry {
        name: "fa-AF",
        english_name: "Persian (Afghanistan)",
    },
    CultureEntry {
        name: "fa-IR",
        english_name: "Persian (Iran)",
    },
    CultureEntry {
        name: "ff-Adlm-BF",
        english_name: "Fula (Adlam, Burkina Faso)",
    },
    CultureEntry {
        name: "ff-Adlm-CM",
        english_name: "Fula (Adlam, Cameroon)",
    },
    CultureEntry {
        name: "ff-Adlm-GH",
        english_name: "Fula (Adlam, Ghana)",
    },
    CultureEntry {
        name: "ff-Adlm-GM",
        english_name: "Fula (Adlam, Gambia)",
    },
    CultureEntry {
        name: "ff-Adlm-GN",
        english_name: "Fula (Adlam, Guinea)",
    },
    CultureEntry {
        name: "ff-Adlm-GW",
        english_name: "Fula (Adlam, Guinea-Bissau)",
    },
    CultureEntry {
        name: "ff-Adlm-LR",
        english_name: "Fula (Adlam, Liberia)",
    },
    CultureEntry {
        name: "ff-Adlm-MR",
        english_name: "Fula (Adlam, Mauritania)",
    },
    CultureEntry {
        name: "ff-Adlm-NE",
        english_name: "Fula (Adlam, Niger)",
    },
    CultureEntry {
        name: "ff-Adlm-NG",
        english_name: "Fula (Adlam, Nigeria)",
    },
    CultureEntry {
        name: "ff-Adlm-SL",
        english_name: "Fula (Adlam, Sierra Leone)",
    },
    CultureEntry {
        name: "ff-Adlm-SN",
        english_name: "Fula (Adlam, Senegal)",
    },
    CultureEntry {
        name: "ff-Latn-BF",
        english_name: "Fula (Latin, Burkina Faso)",
    },
    CultureEntry {
        name: "ff-Latn-CM",
        english_name: "Fula (Latin, Cameroon)",
    },
    CultureEntry {
        name: "ff-Latn-GH",
        english_name: "Fula (Latin, Ghana)",
    },
    CultureEntry {
        name: "ff-Latn-GM",
        english_name: "Fula (Latin, Gambia)",
    },
    CultureEntry {
        name: "ff-Latn-GN",
        english_name: "Fula (Latin, Guinea)",
    },
    CultureEntry {
        name: "ff-Latn-GW",
        english_name: "Fula (Latin, Guinea-Bissau)",
    },
    CultureEntry {
        name: "ff-Latn-LR",
        english_name: "Fula (Latin, Liberia)",
    },
    CultureEntry {
        name: "ff-Latn-MR",
        english_name: "Fula (Latin, Mauritania)",
    },
    CultureEntry {
        name: "ff-Latn-NE",
        english_name: "Fula (Latin, Niger)",
    },
    CultureEntry {
        name: "ff-Latn-NG",
        english_name: "Fula (Latin, Nigeria)",
    },
    CultureEntry {
        name: "ff-Latn-SL",
        english_name: "Fula (Latin, Sierra Leone)",
    },
    CultureEntry {
        name: "ff-Latn-SN",
        english_name: "Fula (Latin, Senegal)",
    },
    CultureEntry {
        name: "fi-FI",
        english_name: "Finnish (Finland)",
    },
    CultureEntry {
        name: "fil-PH",
        english_name: "Filipino (Philippines)",
    },
    CultureEntry {
        name: "fo-DK",
        english_name: "Faroese (Denmark)",
    },
    CultureEntry {
        name: "fo-FO",
        english_name: "Faroese (Faroe Islands)",
    },
    CultureEntry {
        name: "fr-029",
        english_name: "French (Caribbean)",
    },
    CultureEntry {
        name: "fr-BE",
        english_name: "French (Belgium)",
    },
    CultureEntry {
        name: "fr-BF",
        english_name: "French (Burkina Faso)",
    },
    CultureEntry {
        name: "fr-BI",
        english_name: "French (Burundi)",
    },
    CultureEntry {
        name: "fr-BJ",
        english_name: "French (Benin)",
    },
    CultureEntry {
        name: "fr-BL",
        english_name: "French (St. Barthélemy)",
    },
    CultureEntry {
        name: "fr-CA",
        english_name: "French (Canada)",
    },
    CultureEntry {
        name: "fr-CD",
        english_name: "French (Congo [DRC])",
    },
    CultureEntry {
        name: "fr-CF",
        english_name: "French (Central African Republic)",
    },
    CultureEntry {
        name: "fr-CG",
        english_name: "French (Congo)",
    },
    CultureEntry {
        name: "fr-CH",
        english_name: "French (Switzerland)",
    },
    CultureEntry {
        name: "fr-CI",
        english_name: "French (Côte d’Ivoire)",
    },
    CultureEntry {
        name: "fr-CM",
        english_name: "French (Cameroon)",
    },
    CultureEntry {
        name: "fr-DJ",
        english_name: "French (Djibouti)",
    },
    CultureEntry {
        name: "fr-DZ",
        english_name: "French (Algeria)",
    },
    CultureEntry {
        name: "fr-FR",
        english_name: "French (France)",
    },
    CultureEntry {
        name: "fr-GA",
        english_name: "French (Gabon)",
    },
    CultureEntry {
        name: "fr-GF",
        english_name: "French (French Guiana)",
    },
    CultureEntry {
        name: "fr-GN",
        english_name: "French (Guinea)",
    },
    CultureEntry {
        name: "fr-GP",
        english_name: "French (Guadeloupe)",
    },
    CultureEntry {
        name: "fr-GQ",
        english_name: "French (Equatorial Guinea)",
    },
    CultureEntry {
        name: "fr-HT",
        english_name: "French (Haiti)",
    },
    CultureEntry {
        name: "fr-KM",
        english_name: "French (Comoros)",
    },
    CultureEntry {
        name: "fr-LU",
        english_name: "French (Luxembourg)",
    },
    CultureEntry {
        name: "fr-MA",
        english_name: "French (Morocco)",
    },
    CultureEntry {
        name: "fr-MC",
        english_name: "French (Monaco)",
    },
    CultureEntry {
        name: "fr-MF",
        english_name: "French (St. Martin)",
    },
    CultureEntry {
        name: "fr-MG",
        english_name: "French (Madagascar)",
    },
    CultureEntry {
        name: "fr-ML",
        english_name: "French (Mali)",
    },
    CultureEntry {
        name: "fr-MQ",
        english_name: "French (Martinique)",
    },
    CultureEntry {
        name: "fr-MR",
        english_name: "French (Mauritania)",
    },
    CultureEntry {
        name: "fr-MU",
        english_name: "French (Mauritius)",
    },
    CultureEntry {
        name: "fr-NC",
        english_name: "French (New Caledonia)",
    },
    CultureEntry {
        name: "fr-NE",
        english_name: "French (Niger)",
    },
    CultureEntry {
        name: "fr-PF",
        english_name: "French (French Polynesia)",
    },
    CultureEntry {
        name: "fr-PM",
        english_name: "French (St. Pierre & Miquelon)",
    },
    CultureEntry {
        name: "fr-RE",
        english_name: "French (Réunion)",
    },
    CultureEntry {
        name: "fr-RW",
        english_name: "French (Rwanda)",
    },
    CultureEntry {
        name: "fr-SC",
        english_name: "French (Seychelles)",
    },
    CultureEntry {
        name: "fr-SN",
        english_name: "French (Senegal)",
    },
    CultureEntry {
        name: "fr-SY",
        english_name: "French (Syria)",
    },
    CultureEntry {
        name: "fr-TD",
        english_name: "French (Chad)",
    },
    CultureEntry {
        name: "fr-TG",
        english_name: "French (Togo)",
    },
    CultureEntry {
        name: "fr-TN",
        english_name: "French (Tunisia)",
    },
    CultureEntry {
        name: "fr-VU",
        english_name: "French (Vanuatu)",
    },
    CultureEntry {
        name: "fr-WF",
        english_name: "French (Wallis & Futuna)",
    },
    CultureEntry {
        name: "fr-YT",
        english_name: "French (Mayotte)",
    },
    CultureEntry {
        name: "fur-IT",
        english_name: "Friulian (Italy)",
    },
    CultureEntry {
        name: "fy-NL",
        english_name: "Western Frisian (Netherlands)",
    },
    CultureEntry {
        name: "ga-GB",
        english_name: "Irish (United Kingdom)",
    },
    CultureEntry {
        name: "ga-IE",
        english_name: "Irish (Ireland)",
    },
    CultureEntry {
        name: "gd-GB",
        english_name: "Scottish Gaelic (United Kingdom)",
    },
    CultureEntry {
        name: "gl-ES",
        english_name: "Galician (Spain)",
    },
    CultureEntry {
        name: "gn-PY",
        english_name: "Guarani (Paraguay)",
    },
    CultureEntry {
        name: "gsw-CH",
        english_name: "Swiss German (Switzerland)",
    },
    CultureEntry {
        name: "gsw-FR",
        english_name: "Swiss German (France)",
    },
    CultureEntry {
        name: "gsw-LI",
        english_name: "Swiss German (Liechtenstein)",
    },
    CultureEntry {
        name: "gu-IN",
        english_name: "Gujarati (India)",
    },
    CultureEntry {
        name: "guz-KE",
        english_name: "Gusii (Kenya)",
    },
    CultureEntry {
        name: "gv-IM",
        english_name: "Manx (Isle of Man)",
    },
    CultureEntry {
        name: "ha-GH",
        english_name: "Hausa (Ghana)",
    },
    CultureEntry {
        name: "ha-NE",
        english_name: "Hausa (Niger)",
    },
    CultureEntry {
        name: "ha-NG",
        english_name: "Hausa (Nigeria)",
    },
    CultureEntry {
        name: "haw-US",
        english_name: "Hawaiian (United States)",
    },
    CultureEntry {
        name: "he-IL",
        english_name: "Hebrew (Israel)",
    },
    CultureEntry {
        name: "hi-IN",
        english_name: "Hindi (India)",
    },
    CultureEntry {
        name: "hi-Latn-IN",
        english_name: "Hindi (Latin, India)",
    },
    CultureEntry {
        name: "hr-BA",
        english_name: "Croatian (Bosnia & Herzegovina)",
    },
    CultureEntry {
        name: "hr-HR",
        english_name: "Croatian (Croatia)",
    },
    CultureEntry {
        name: "hsb-DE",
        english_name: "Upper Sorbian (Germany)",
    },
    CultureEntry {
        name: "hu-HU",
        english_name: "Hungarian (Hungary)",
    },
    CultureEntry {
        name: "hy-AM",
        english_name: "Armenian (Armenia)",
    },
    CultureEntry {
        name: "ia-001",
        english_name: "Interlingua (world)",
    },
    CultureEntry {
        name: "ibb-NG",
        english_name: "Ibibio (Nigeria)",
    },
    CultureEntry {
        name: "id-ID",
        english_name: "Indonesian (Indonesia)",
    },
    CultureEntry {
        name: "ig-NG",
        english_name: "Igbo (Nigeria)",
    },
    CultureEntry {
        name: "ii-CN",
        english_name: "Yi (China)",
    },
    CultureEntry {
        name: "is-IS",
        english_name: "Icelandic (Iceland)",
    },
    CultureEntry {
        name: "it-CH",
        english_name: "Italian (Switzerland)",
    },
    CultureEntry {
        name: "it-IT",
        english_name: "Italian (Italy)",
    },
    CultureEntry {
        name: "it-SM",
        english_name: "Italian (San Marino)",
    },
    CultureEntry {
        name: "it-VA",
        english_name: "Italian (Vatican City)",
    },
    CultureEntry {
        name: "iu-CA",
        english_name: "Inuktitut (Canada)",
    },
    CultureEntry {
        name: "iu-Latn-CA",
        english_name: "Inuktitut (Latin, Canada)",
    },
    CultureEntry {
        name: "ja-JP",
        english_name: "Japanese (Japan)",
    },
    CultureEntry {
        name: "jgo-CM",
        english_name: "Ngomba (Cameroon)",
    },
    CultureEntry {
        name: "jmc-TZ",
        english_name: "Machame (Tanzania)",
    },
    CultureEntry {
        name: "jv-ID",
        english_name: "Javanese (Indonesia)",
    },
    CultureEntry {
        name: "jv-Java-ID",
        english_name: "Javanese (Javanese, Indonesia)",
    },
    CultureEntry {
        name: "ka-GE",
        english_name: "Georgian (Georgia)",
    },
    CultureEntry {
        name: "kab-DZ",
        english_name: "Kabyle (Algeria)",
    },
    CultureEntry {
        name: "kam-KE",
        english_name: "Kamba (Kenya)",
    },
    CultureEntry {
        name: "kde-TZ",
        english_name: "Makonde (Tanzania)",
    },
    CultureEntry {
        name: "kea-CV",
        english_name: "Kabuverdianu (Cabo Verde)",
    },
    CultureEntry {
        name: "kgp-BR",
        english_name: "Kaingang (Brazil)",
    },
    CultureEntry {
        name: "khq-ML",
        english_name: "Koyra Chiini (Mali)",
    },
    CultureEntry {
        name: "ki-KE",
        english_name: "Kikuyu (Kenya)",
    },
    CultureEntry {
        name: "kk-KZ",
        english_name: "Kazakh (Kazakhstan)",
    },
    CultureEntry {
        name: "kkj-CM",
        english_name: "Kako (Cameroon)",
    },
    CultureEntry {
        name: "kl-GL",
        english_name: "Kalaallisut (Greenland)",
    },
    CultureEntry {
        name: "kln-KE",
        english_name: "Kalenjin (Kenya)",
    },
    CultureEntry {
        name: "km-KH",
        english_name: "Khmer (Cambodia)",
    },
    CultureEntry {
        name: "kn-IN",
        english_name: "Kannada (India)",
    },
    CultureEntry {
        name: "ko-KP",
        english_name: "Korean (North Korea)",
    },
    CultureEntry {
        name: "ko-KR",
        english_name: "Korean (Korea)",
    },
    CultureEntry {
        name: "kok-IN",
        english_name: "Konkani (India)",
    },
    CultureEntry {
        name: "kr-Latn-NG",
        english_name: "Kanuri (Latin, Nigeria)",
    },
    CultureEntry {
        name: "ks-Arab-IN",
        english_name: "Kashmiri (Arabic, India)",
    },
    CultureEntry {
        name: "ks-Deva-IN",
        english_name: "Kashmiri (Devanagari, India)",
    },
    CultureEntry {
        name: "ksb-TZ",
        english_name: "Shambala (Tanzania)",
    },
    CultureEntry {
        name: "ksf-CM",
        english_name: "Bafia (Cameroon)",
    },
    CultureEntry {
        name: "ksh-DE",
        english_name: "Colognian (Germany)",
    },
    CultureEntry {
        name: "kw-GB",
        english_name: "Cornish (United Kingdom)",
    },
    CultureEntry {
        name: "ky-KG",
        english_name: "Kyrgyz (Kyrgyzstan)",
    },
    CultureEntry {
        name: "la-VA",
        english_name: "Latin (Vatican City)",
    },
    CultureEntry {
        name: "lag-TZ",
        english_name: "Langi (Tanzania)",
    },
    CultureEntry {
        name: "lb-LU",
        english_name: "Luxembourgish (Luxembourg)",
    },
    CultureEntry {
        name: "lg-UG",
        english_name: "Ganda (Uganda)",
    },
    CultureEntry {
        name: "lkt-US",
        english_name: "Lakota (United States)",
    },
    CultureEntry {
        name: "ln-AO",
        english_name: "Lingala (Angola)",
    },
    CultureEntry {
        name: "ln-CD",
        english_name: "Lingala (Congo [DRC])",
    },
    CultureEntry {
        name: "ln-CF",
        english_name: "Lingala (Central African Republic)",
    },
    CultureEntry {
        name: "ln-CG",
        english_name: "Lingala (Congo)",
    },
    CultureEntry {
        name: "lo-LA",
        english_name: "Lao (Laos)",
    },
    CultureEntry {
        name: "lrc-IQ",
        english_name: "Northern Luri (Iraq)",
    },
    CultureEntry {
        name: "lrc-IR",
        english_name: "Northern Luri (Iran)",
    },
    CultureEntry {
        name: "lt-LT",
        english_name: "Lithuanian (Lithuania)",
    },
    CultureEntry {
        name: "lu-CD",
        english_name: "Luba-Katanga (Congo [DRC])",
    },
    CultureEntry {
        name: "luo-KE",
        english_name: "Luo (Kenya)",
    },
    CultureEntry {
        name: "luy-KE",
        english_name: "Luyia (Kenya)",
    },
    CultureEntry {
        name: "lv-LV",
        english_name: "Latvian (Latvia)",
    },
    CultureEntry {
        name: "mai-IN",
        english_name: "Maithili (India)",
    },
    CultureEntry {
        name: "mas-KE",
        english_name: "Masai (Kenya)",
    },
    CultureEntry {
        name: "mas-TZ",
        english_name: "Masai (Tanzania)",
    },
    CultureEntry {
        name: "mer-KE",
        english_name: "Meru (Kenya)",
    },
    CultureEntry {
        name: "mfe-MU",
        english_name: "Morisyen (Mauritius)",
    },
    CultureEntry {
        name: "mg-MG",
        english_name: "Malagasy (Madagascar)",
    },
    CultureEntry {
        name: "mgh-MZ",
        english_name: "Makhuwa-Meetto (Mozambique)",
    },
    CultureEntry {
        name: "mgo-CM",
        english_name: "Metaʼ (Cameroon)",
    },
    CultureEntry {
        name: "mi-NZ",
        english_name: "Māori (New Zealand)",
    },
    CultureEntry {
        name: "mk-MK",
        english_name: "Macedonian (North Macedonia)",
    },
    CultureEntry {
        name: "ml-IN",
        english_name: "Malayalam (India)",
    },
    CultureEntry {
        name: "mn-MN",
        english_name: "Mongolian (Mongolia)",
    },
    CultureEntry {
        name: "mn-Mong-CN",
        english_name: "Mongolian (Mongolian, China)",
    },
    CultureEntry {
        name: "mn-Mong-MN",
        english_name: "Mongolian (Mongolian, Mongolia)",
    },
    CultureEntry {
        name: "mni-Beng-IN",
        english_name: "Manipuri (Bangla, India)",
    },
    CultureEntry {
        name: "moh-CA",
        english_name: "Mohawk (Canada)",
    },
    CultureEntry {
        name: "mr-IN",
        english_name: "Marathi (India)",
    },
    CultureEntry {
        name: "ms-BN",
        english_name: "Malay (Brunei)",
    },
    CultureEntry {
        name: "ms-ID",
        english_name: "Malay (Indonesia)",
    },
    CultureEntry {
        name: "ms-MY",
        english_name: "Malay (Malaysia)",
    },
    CultureEntry {
        name: "ms-SG",
        english_name: "Malay (Singapore)",
    },
    CultureEntry {
        name: "mt-MT",
        english_name: "Maltese (Malta)",
    },
    CultureEntry {
        name: "mua-CM",
        english_name: "Mundang (Cameroon)",
    },
    CultureEntry {
        name: "my-MM",
        english_name: "Burmese (Myanmar)",
    },
    CultureEntry {
        name: "mzn-IR",
        english_name: "Mazanderani (Iran)",
    },
    CultureEntry {
        name: "naq-NA",
        english_name: "Nama (Namibia)",
    },
    CultureEntry {
        name: "nb-NO",
        english_name: "Norwegian Bokmål (Norway)",
    },
    CultureEntry {
        name: "nb-SJ",
        english_name: "Norwegian Bokmål (Svalbard & Jan Mayen)",
    },
    CultureEntry {
        name: "nd-ZW",
        english_name: "North Ndebele (Zimbabwe)",
    },
    CultureEntry {
        name: "nds-DE",
        english_name: "Low German (Germany)",
    },
    CultureEntry {
        name: "nds-NL",
        english_name: "Low German (Netherlands)",
    },
    CultureEntry {
        name: "ne-IN",
        english_name: "Nepali (India)",
    },
    CultureEntry {
        name: "ne-NP",
        english_name: "Nepali (Nepal)",
    },
    CultureEntry {
        name: "nl-AW",
        english_name: "Dutch (Aruba)",
    },
    CultureEntry {
        name: "nl-BE",
        english_name: "Dutch (Belgium)",
    },
    CultureEntry {
        name: "nl-BQ",
        english_name: "Dutch (Bonaire, Sint Eustatius and Saba)",
    },
    CultureEntry {
        name: "nl-CW",
        english_name: "Dutch (Curaçao)",
    },
    CultureEntry {
        name: "nl-NL",
        english_name: "Dutch (Netherlands)",
    },
    CultureEntry {
        name: "nl-SR",
        english_name: "Dutch (Suriname)",
    },
    CultureEntry {
        name: "nl-SX",
        english_name: "Dutch (Sint Maarten)",
    },
    CultureEntry {
        name: "nmg-CM",
        english_name: "Kwasio (Cameroon)",
    },
    CultureEntry {
        name: "nn-NO",
        english_name: "Norwegian Nynorsk (Norway)",
    },
    CultureEntry {
        name: "nnh-CM",
        english_name: "Ngiemboon (Cameroon)",
    },
    CultureEntry {
        name: "nqo-GN",
        english_name: "N’Ko (Guinea)",
    },
    CultureEntry {
        name: "nr-ZA",
        english_name: "South Ndebele (South Africa)",
    },
    CultureEntry {
        name: "nso-ZA",
        english_name: "Sesotho sa Leboa (South Africa)",
    },
    CultureEntry {
        name: "nus-SS",
        english_name: "Nuer (South Sudan)",
    },
    CultureEntry {
        name: "nyn-UG",
        english_name: "Nyankole (Uganda)",
    },
    CultureEntry {
        name: "oc-ES",
        english_name: "Occitan (Spain)",
    },
    CultureEntry {
        name: "oc-FR",
        english_name: "Occitan (France)",
    },
    CultureEntry {
        name: "om-ET",
        english_name: "Oromo (Ethiopia)",
    },
    CultureEntry {
        name: "om-KE",
        english_name: "Oromo (Kenya)",
    },
    CultureEntry {
        name: "or-IN",
        english_name: "Odia (India)",
    },
    CultureEntry {
        name: "os-GE",
        english_name: "Ossetic (Georgia)",
    },
    CultureEntry {
        name: "os-RU",
        english_name: "Ossetic (Russia)",
    },
    CultureEntry {
        name: "pa-Arab-PK",
        english_name: "Punjabi (Arabic, Pakistan)",
    },
    CultureEntry {
        name: "pa-Guru-IN",
        english_name: "Punjabi (Gurmukhi, India)",
    },
    CultureEntry {
        name: "pap-029",
        english_name: "Papiamento (Caribbean)",
    },
    CultureEntry {
        name: "pcm-NG",
        english_name: "Nigerian Pidgin (Nigeria)",
    },
    CultureEntry {
        name: "pl-PL",
        english_name: "Polish (Poland)",
    },
    CultureEntry {
        name: "prg-001",
        english_name: "Prussian (world)",
    },
    CultureEntry {
        name: "ps-AF",
        english_name: "Pashto (Afghanistan)",
    },
    CultureEntry {
        name: "ps-PK",
        english_name: "Pashto (Pakistan)",
    },
    CultureEntry {
        name: "pt-AO",
        english_name: "Portuguese (Angola)",
    },
    CultureEntry {
        name: "pt-BR",
        english_name: "Portuguese (Brazil)",
    },
    CultureEntry {
        name: "pt-CH",
        english_name: "Portuguese (Switzerland)",
    },
    CultureEntry {
        name: "pt-CV",
        english_name: "Portuguese (Cabo Verde)",
    },
    CultureEntry {
        name: "pt-GQ",
        english_name: "Portuguese (Equatorial Guinea)",
    },
    CultureEntry {
        name: "pt-GW",
        english_name: "Portuguese (Guinea-Bissau)",
    },
    CultureEntry {
        name: "pt-LU",
        english_name: "Portuguese (Luxembourg)",
    },
    CultureEntry {
        name: "pt-MO",
        english_name: "Portuguese (Macao SAR)",
    },
    CultureEntry {
        name: "pt-MZ",
        english_name: "Portuguese (Mozambique)",
    },
    CultureEntry {
        name: "pt-PT",
        english_name: "Portuguese (Portugal)",
    },
    CultureEntry {
        name: "pt-ST",
        english_name: "Portuguese (São Tomé & Príncipe)",
    },
    CultureEntry {
        name: "pt-TL",
        english_name: "Portuguese (Timor-Leste)",
    },
    CultureEntry {
        name: "qu-BO",
        english_name: "Quechua (Bolivia)",
    },
    CultureEntry {
        name: "qu-EC",
        english_name: "Quechua (Ecuador)",
    },
    CultureEntry {
        name: "qu-PE",
        english_name: "Quechua (Peru)",
    },
    CultureEntry {
        name: "quc-GT",
        english_name: "Kʼicheʼ (Guatemala)",
    },
    CultureEntry {
        name: "raj-IN",
        english_name: "Rajasthani (India)",
    },
    CultureEntry {
        name: "rm-CH",
        english_name: "Romansh (Switzerland)",
    },
    CultureEntry {
        name: "rn-BI",
        english_name: "Rundi (Burundi)",
    },
    CultureEntry {
        name: "ro-MD",
        english_name: "Romanian (Moldova)",
    },
    CultureEntry {
        name: "ro-RO",
        english_name: "Romanian (Romania)",
    },
    CultureEntry {
        name: "rof-TZ",
        english_name: "Rombo (Tanzania)",
    },
    CultureEntry {
        name: "ru-BY",
        english_name: "Russian (Belarus)",
    },
    CultureEntry {
        name: "ru-KG",
        english_name: "Russian (Kyrgyzstan)",
    },
    CultureEntry {
        name: "ru-KZ",
        english_name: "Russian (Kazakhstan)",
    },
    CultureEntry {
        name: "ru-MD",
        english_name: "Russian (Moldova)",
    },
    CultureEntry {
        name: "ru-RU",
        english_name: "Russian (Russia)",
    },
    CultureEntry {
        name: "ru-UA",
        english_name: "Russian (Ukraine)",
    },
    CultureEntry {
        name: "rw-RW",
        english_name: "Kinyarwanda (Rwanda)",
    },
    CultureEntry {
        name: "rwk-TZ",
        english_name: "Rwa (Tanzania)",
    },
    CultureEntry {
        name: "sa-IN",
        english_name: "Sanskrit (India)",
    },
    CultureEntry {
        name: "sah-RU",
        english_name: "Yakut (Russia)",
    },
    CultureEntry {
        name: "saq-KE",
        english_name: "Samburu (Kenya)",
    },
    CultureEntry {
        name: "sat-Olck-IN",
        english_name: "Santali (Ol Chiki, India)",
    },
    CultureEntry {
        name: "sbp-TZ",
        english_name: "Sangu (Tanzania)",
    },
    CultureEntry {
        name: "sc-IT",
        english_name: "Sardinian (Italy)",
    },
    CultureEntry {
        name: "sd-Arab-PK",
        english_name: "Sindhi (Arabic, Pakistan)",
    },
    CultureEntry {
        name: "sd-Deva-IN",
        english_name: "Sindhi (Devanagari, India)",
    },
    CultureEntry {
        name: "se-FI",
        english_name: "Northern Sami (Finland)",
    },
    CultureEntry {
        name: "se-NO",
        english_name: "Northern Sami (Norway)",
    },
    CultureEntry {
        name: "se-SE",
        english_name: "Northern Sami (Sweden)",
    },
    CultureEntry {
        name: "seh-MZ",
        english_name: "Sena (Mozambique)",
    },
    CultureEntry {
        name: "ses-ML",
        english_name: "Koyraboro Senni (Mali)",
    },
    CultureEntry {
        name: "sg-CF",
        english_name: "Sango (Central African Republic)",
    },
    CultureEntry {
        name: "shi-Latn-MA",
        english_name: "Tachelhit (Latin, Morocco)",
    },
    CultureEntry {
        name: "shi-Tfng-MA",
        english_name: "Tachelhit (Tifinagh, Morocco)",
    },
    CultureEntry {
        name: "si-LK",
        english_name: "Sinhala (Sri Lanka)",
    },
    CultureEntry {
        name: "sk-SK",
        english_name: "Slovak (Slovakia)",
    },
    CultureEntry {
        name: "sl-SI",
        english_name: "Slovenian (Slovenia)",
    },
    CultureEntry {
        name: "sma-NO",
        english_name: "Southern Sami (Norway)",
    },
    CultureEntry {
        name: "sma-SE",
        english_name: "Southern Sami (Sweden)",
    },
    CultureEntry {
        name: "smj-NO",
        english_name: "Lule Sami (Norway)",
    },
    CultureEntry {
        name: "smj-SE",
        english_name: "Lule Sami (Sweden)",
    },
    CultureEntry {
        name: "smn-FI",
        english_name: "Inari Sami (Finland)",
    },
    CultureEntry {
        name: "sms-FI",
        english_name: "Skolt Sami (Finland)",
    },
    CultureEntry {
        name: "sn-ZW",
        english_name: "Shona (Zimbabwe)",
    },
    CultureEntry {
        name: "so-DJ",
        english_name: "Somali (Djibouti)",
    },
    CultureEntry {
        name: "so-ET",
        english_name: "Somali (Ethiopia)",
    },
    CultureEntry {
        name: "so-KE",
        english_name: "Somali (Kenya)",
    },
    CultureEntry {
        name: "so-SO",
        english_name: "Somali (Somalia)",
    },
    CultureEntry {
        name: "sq-AL",
        english_name: "Albanian (Albania)",
    },
    CultureEntry {
        name: "sq-MK",
        english_name: "Albanian (North Macedonia)",
    },
    CultureEntry {
        name: "sq-XK",
        english_name: "Albanian (Kosovo)",
    },
    CultureEntry {
        name: "sr-Cyrl-BA",
        english_name: "Serbian (Cyrillic, Bosnia & Herzegovina)",
    },
    CultureEntry {
        name: "sr-Cyrl-ME",
        english_name: "Serbian (Cyrillic, Montenegro)",
    },
    CultureEntry {
        name: "sr-Cyrl-RS",
        english_name: "Serbian (Cyrillic, Serbia)",
    },
    CultureEntry {
        name: "sr-Cyrl-XK",
        english_name: "Serbian (Cyrillic, Kosovo)",
    },
    CultureEntry {
        name: "sr-Latn-BA",
        english_name: "Serbian (Latin, Bosnia & Herzegovina)",
    },
    CultureEntry {
        name: "sr-Latn-ME",
        english_name: "Serbian (Latin, Montenegro)",
    },
    CultureEntry {
        name: "sr-Latn-RS",
        english_name: "Serbian (Latin, Serbia)",
    },
    CultureEntry {
        name: "sr-Latn-XK",
        english_name: "Serbian (Latin, Kosovo)",
    },
    CultureEntry {
        name: "ss-SZ",
        english_name: "siSwati (Eswatini)",
    },
    CultureEntry {
        name: "ss-ZA",
        english_name: "siSwati (South Africa)",
    },
    CultureEntry {
        name: "ssy-ER",
        english_name: "Saho (Eritrea)",
    },
    CultureEntry {
        name: "st-LS",
        english_name: "Sesotho (Lesotho)",
    },
    CultureEntry {
        name: "st-ZA",
        english_name: "Sesotho (South Africa)",
    },
    CultureEntry {
        name: "su-Latn-ID",
        english_name: "Sundanese (Latin, Indonesia)",
    },
    CultureEntry {
        name: "sv-AX",
        english_name: "Swedish (Åland Islands)",
    },
    CultureEntry {
        name: "sv-FI",
        english_name: "Swedish (Finland)",
    },
    CultureEntry {
        name: "sv-SE",
        english_name: "Swedish (Sweden)",
    },
    CultureEntry {
        name: "sw-CD",
        english_name: "Kiswahili (Congo [DRC])",
    },
    CultureEntry {
        name: "sw-KE",
        english_name: "Kiswahili (Kenya)",
    },
    CultureEntry {
        name: "sw-TZ",
        english_name: "Kiswahili (Tanzania)",
    },
    CultureEntry {
        name: "sw-UG",
        english_name: "Kiswahili (Uganda)",
    },
    CultureEntry {
        name: "syr-SY",
        english_name: "Syriac (Syria)",
    },
    CultureEntry {
        name: "ta-IN",
        english_name: "Tamil (India)",
    },
    CultureEntry {
        name: "ta-LK",
        english_name: "Tamil (Sri Lanka)",
    },
    CultureEntry {
        name: "ta-MY",
        english_name: "Tamil (Malaysia)",
    },
    CultureEntry {
        name: "ta-SG",
        english_name: "Tamil (Singapore)",
    },
    CultureEntry {
        name: "te-IN",
        english_name: "Telugu (India)",
    },
    CultureEntry {
        name: "teo-KE",
        english_name: "Teso (Kenya)",
    },
    CultureEntry {
        name: "teo-UG",
        english_name: "Teso (Uganda)",
    },
    CultureEntry {
        name: "tg-TJ",
        english_name: "Tajik (Tajikistan)",
    },
    CultureEntry {
        name: "th-TH",
        english_name: "Thai (Thailand)",
    },
    CultureEntry {
        name: "ti-ER",
        english_name: "Tigrinya (Eritrea)",
    },
    CultureEntry {
        name: "ti-ET",
        english_name: "Tigrinya (Ethiopia)",
    },
    CultureEntry {
        name: "tig-ER",
        english_name: "Tigre (Eritrea)",
    },
    CultureEntry {
        name: "tk-TM",
        english_name: "Turkmen (Turkmenistan)",
    },
    CultureEntry {
        name: "tn-BW",
        english_name: "Setswana (Botswana)",
    },
    CultureEntry {
        name: "tn-ZA",
        english_name: "Setswana (South Africa)",
    },
    CultureEntry {
        name: "to-TO",
        english_name: "Tongan (Tonga)",
    },
    CultureEntry {
        name: "tr-CY",
        english_name: "Turkish (Cyprus)",
    },
    CultureEntry {
        name: "tr-TR",
        english_name: "Turkish (Türkiye)",
    },
    CultureEntry {
        name: "ts-ZA",
        english_name: "Xitsonga (South Africa)",
    },
    CultureEntry {
        name: "tt-RU",
        english_name: "Tatar (Russia)",
    },
    CultureEntry {
        name: "twq-NE",
        english_name: "Tasawaq (Niger)",
    },
    CultureEntry {
        name: "tzm-Arab-MA",
        english_name: "Central Atlas Tamazight (Arabic, Morocco)",
    },
    CultureEntry {
        name: "tzm-DZ",
        english_name: "Central Atlas Tamazight (Algeria)",
    },
    CultureEntry {
        name: "tzm-MA",
        english_name: "Central Atlas Tamazight (Morocco)",
    },
    CultureEntry {
        name: "tzm-Tfng-MA",
        english_name: "Central Atlas Tamazight (Tifinagh, Morocco)",
    },
    CultureEntry {
        name: "ug-CN",
        english_name: "Uyghur (China)",
    },
    CultureEntry {
        name: "uk-UA",
        english_name: "Ukrainian (Ukraine)",
    },
    CultureEntry {
        name: "ur-IN",
        english_name: "Urdu (India)",
    },
    CultureEntry {
        name: "ur-PK",
        english_name: "Urdu (Pakistan)",
    },
    CultureEntry {
        name: "uz-Arab-AF",
        english_name: "Uzbek (Arabic, Afghanistan)",
    },
    CultureEntry {
        name: "uz-Cyrl-UZ",
        english_name: "Uzbek (Cyrillic, Uzbekistan)",
    },
    CultureEntry {
        name: "uz-Latn-UZ",
        english_name: "Uzbek (Latin, Uzbekistan)",
    },
    CultureEntry {
        name: "vai-Latn-LR",
        english_name: "Vai (Latin, Liberia)",
    },
    CultureEntry {
        name: "vai-Vaii-LR",
        english_name: "Vai (Vai, Liberia)",
    },
    CultureEntry {
        name: "ve-ZA",
        english_name: "Venda (South Africa)",
    },
    CultureEntry {
        name: "vi-VN",
        english_name: "Vietnamese (Vietnam)",
    },
    CultureEntry {
        name: "vo-001",
        english_name: "Volapük (world)",
    },
    CultureEntry {
        name: "vun-TZ",
        english_name: "Vunjo (Tanzania)",
    },
    CultureEntry {
        name: "wae-CH",
        english_name: "Walser (Switzerland)",
    },
    CultureEntry {
        name: "wal-ET",
        english_name: "Wolaytta (Ethiopia)",
    },
    CultureEntry {
        name: "wo-SN",
        english_name: "Wolof (Senegal)",
    },
    CultureEntry {
        name: "xh-ZA",
        english_name: "isiXhosa (South Africa)",
    },
    CultureEntry {
        name: "xog-UG",
        english_name: "Soga (Uganda)",
    },
    CultureEntry {
        name: "yav-CM",
        english_name: "Yangben (Cameroon)",
    },
    CultureEntry {
        name: "yi-001",
        english_name: "Yiddish (world)",
    },
    CultureEntry {
        name: "yo-BJ",
        english_name: "Yoruba (Benin)",
    },
    CultureEntry {
        name: "yo-NG",
        english_name: "Yoruba (Nigeria)",
    },
    CultureEntry {
        name: "yrl-BR",
        english_name: "Nheengatu (Brazil)",
    },
    CultureEntry {
        name: "yrl-CO",
        english_name: "Nheengatu (Colombia)",
    },
    CultureEntry {
        name: "yrl-VE",
        english_name: "Nheengatu (Venezuela)",
    },
    CultureEntry {
        name: "zgh-MA",
        english_name: "Standard Moroccan Tamazight (Morocco)",
    },
    CultureEntry {
        name: "zh-Hans-CN",
        english_name: "Chinese (Simplified, China)",
    },
    CultureEntry {
        name: "zh-Hans-HK",
        english_name: "Chinese (Simplified, Hong Kong SAR)",
    },
    CultureEntry {
        name: "zh-Hans-MO",
        english_name: "Chinese (Simplified, Macao SAR)",
    },
    CultureEntry {
        name: "zh-Hans-SG",
        english_name: "Chinese (Simplified, Singapore)",
    },
    CultureEntry {
        name: "zh-Hant-HK",
        english_name: "Chinese (Traditional, Hong Kong SAR)",
    },
    CultureEntry {
        name: "zh-Hant-MO",
        english_name: "Chinese (Traditional, Macao SAR)",
    },
    CultureEntry {
        name: "zh-Hant-TW",
        english_name: "Chinese (Traditional, Taiwan)",
    },
    CultureEntry {
        name: "zu-ZA",
        english_name: "isiZulu (South Africa)",
    },
];

/// `get_cultures` filter evaluation. `filter` `None` or `""` = no
/// filter; otherwise case-insensitive substring match on `name` or
/// `english_name`. `selected` = currently chosen names
/// (`video_languages_filter`); selected entries are returned first
/// (in `CULTURES` order among themselves) whether or not they match
/// `filter`. Unknown selected names are not invented.
pub fn get_cultures(filter: Option<String>, selected: &[String]) -> Vec<CultureView> {
    let search = filter.unwrap_or_default().to_lowercase();
    let search_active = !search.is_empty();
    let mut selected_views = Vec::new();
    let mut not_selected_views = Vec::new();
    for culture in CULTURES {
        let is_selected = selected.iter().any(|name| name == culture.name);
        if is_selected {
            selected_views.push(CultureView {
                name: culture.name.to_string(),
                english_name: culture.english_name.to_string(),
                selected: true,
            });
        } else {
            let matches = !search_active
                || culture.name.to_lowercase().contains(&search)
                || culture.english_name.to_lowercase().contains(&search);
            if matches {
                not_selected_views.push(CultureView {
                    name: culture.name.to_string(),
                    english_name: culture.english_name.to_string(),
                    selected: false,
                });
            }
        }
    }
    let mut result = selected_views;
    result.extend(not_selected_views);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cultures_list_is_embedded_sorted_and_unique() {
        assert!(!CULTURES.is_empty());
        let mut names: Vec<&str> = CULTURES.iter().map(|c| c.name).collect();
        let original_len = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), original_len, "no duplicate names");
        // sorted by name like C# CulturesSource.AllCultureInfos
        let mut sorted = CULTURES.to_vec();
        sorted.sort_by(|a, b| a.name.cmp(b.name));
        let actual: Vec<&str> = CULTURES.iter().map(|c| c.name).collect();
        let expected: Vec<&str> = sorted.iter().map(|c| c.name).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn get_cultures_empty_filter_returns_everything() {
        let selected = vec!["en-US".to_string()];
        let all_none = get_cultures(None, &selected);
        let all_empty = get_cultures(Some(String::new()), &selected);
        assert_eq!(all_none.len(), CULTURES.len());
        assert_eq!(all_empty.len(), CULTURES.len());
        // selected item always first
        assert_eq!(all_none[0].name, "en-US");
        assert!(all_none[0].selected);
        assert_eq!(all_none[1..].len(), CULTURES.len() - 1);
    }

    #[test]
    fn get_cultures_selected_first_even_when_not_matching_search() {
        let selected = vec!["en-US".to_string()];
        let results = get_cultures(Some("germany".to_string()), &selected);
        assert!(!results.is_empty());
        assert_eq!(results[0].name, "en-US");
        assert!(results[0].selected);
        // the rest are unselected matches
        assert!(results.len() > 1, "{results:?}");
        assert!(results[1..].iter().all(|c| !c.selected));
        // en-US itself wouldn't match "germany" but is included first.
        assert!(!results[1..].iter().any(|c| c.name == "en-US"));
    }

    #[test]
    fn get_cultures_search_matches_name_and_english_name_case_insensitively() {
        // name match
        let by_name = get_cultures(Some("EN-gb".to_string()), &[]);
        assert!(by_name.iter().any(|c| c.name == "en-GB"), "{by_name:?}");
        // english-name match
        let by_english = get_cultures(Some("gErMaN".to_string()), &[]);
        let de = by_english
            .iter()
            .find(|c| c.name == "de-DE")
            .expect("de-DE");
        assert!(de.english_name.to_lowercase().contains("german"));
        // miss
        let none = get_cultures(Some("no-such-culture-xyzzy".to_string()), &[]);
        assert!(none.is_empty());
    }

    #[test]
    fn get_cultures_selected_marked_and_first_sorted_among_themselves() {
        let selected = vec!["de-DE".to_string(), "en-US".to_string()];
        let results = get_cultures(None, &selected);
        assert_eq!(results[0].name, "de-DE");
        assert_eq!(results[1].name, "en-US");
        assert!(results[0].selected && results[1].selected);
        assert!(results[2..].iter().all(|c| !c.selected));
        let total_selected = results.iter().filter(|c| c.selected).count();
        assert_eq!(total_selected, 2);
    }

    #[test]
    fn get_cultures_unknown_selected_names_do_not_appear() {
        let selected = vec!["no-such-culture-xyzzy".to_string()];
        let results = get_cultures(None, &selected);
        assert_eq!(results.len(), CULTURES.len());
        assert!(!results.iter().any(|c| c.name == "no-such-culture-xyzzy"));
    }

    #[test]
    fn known_core_cultures_exist_with_english_names() {
        let en_us = CULTURES.iter().find(|c| c.name == "en-US").expect("en-US");
        assert_eq!(en_us.english_name, "English (United States)");
        let de_de = CULTURES.iter().find(|c| c.name == "de-DE").expect("de-DE");
        assert_eq!(de_de.english_name, "German (Germany)");
    }
}
