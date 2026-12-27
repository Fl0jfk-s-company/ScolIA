//! Traduction des messages aux familles (I-015). La traduction n'est qu'une aide à la lecture : le message d'origine fait foi.

use serde::{Deserialize, Serialize};

/// Langues proposées, avec leur nom écrit dans la langue elle-même.
pub const LANGUES_TRADUCTION: [(&str, &str); 10] = [
    ("fr", "Français"),
    ("en", "English"),
    ("ar", "العربية"),
    ("es", "Español"),
    ("pt", "Português"),
    ("tr", "Türkçe"),
    ("ro", "Română"),
    ("uk", "Українська"),
    ("ru", "Русский"),
    ("zh", "中文"),
];

/// Langue ramenée à sa base (`fa-AF` devient `fa`), en minuscules.
pub fn langue_de_base(code: &str) -> String {
    code.trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Mention fixe sous toute traduction, écrite d'avance (jamais produite par le modèle).
pub fn mention(langue: &str) -> &'static str {
    match langue {
        "en" => "Automatic translation. Only the original message is authoritative.",
        "ar" => "ترجمة آلية. النص الأصلي وحده هو المعتمد.",
        "es" => "Traducción automática. Solo el mensaje original es válido.",
        "pt" => "Tradução automática. Só a mensagem original faz fé.",
        "tr" => "Otomatik çeviri. Yalnızca asıl mesaj geçerlidir.",
        "ro" => "Traducere automată. Doar mesajul original este valabil.",
        "uk" => "Автоматичний переклад. Чинним є лише оригінал повідомлення.",
        "ru" => "Автоматический перевод. Юридическую силу имеет только оригинал сообщения.",
        "zh" => "机器翻译。仅原文有效。",
        _ => "Traduction automatique. Seul le message d'origine fait foi.",
    }
}

/// Message non traduit (le motif, santé comprise, n'est jamais dit).
pub fn phrase_refus(langue: &str) -> &'static str {
    match langue {
        "en" => "This message is not translated automatically. Please contact the school.",
        "ar" => "لا تتم ترجمة هذه الرسالة آليا. يرجى الاتصال بالمؤسسة.",
        "es" => "Este mensaje no se traduce automáticamente. Póngase en contacto con el centro.",
        "pt" => "Esta mensagem não é traduzida automaticamente. Contacte a escola.",
        "tr" => "Bu mesaj otomatik olarak çevrilmiyor. Lütfen okulla iletişime geçin.",
        "ro" => "Acest mesaj nu este tradus automat. Contactați școala.",
        "uk" => "Це повідомлення не перекладається автоматично. Зверніться до навчального закладу.",
        "ru" => "Это сообщение не переводится автоматически. Свяжитесь с учебным заведением.",
        "zh" => "此消息不进行自动翻译。请联系学校。",
        _ => "Ce message n'est pas traduit automatiquement. Contactez l'établissement.",
    }
}

/// Document, pièce ou mot à signer : à lire en français.
pub fn phrase_document(langue: &str) -> &'static str {
    match langue {
        "en" => "Document to be read in French. Ask the school for help.",
        "ar" => "وثيقة تقرأ بالفرنسية. اطلب المساعدة من المؤسسة.",
        "es" => "Documento para leer en francés. Pida ayuda al centro.",
        "pt" => "Documento para ler em francês. Peça ajuda à escola.",
        "tr" => "Belge Fransızca okunmalıdır. Okuldan yardım isteyin.",
        "ro" => "Document de citit în franceză. Cereți ajutor școlii.",
        "uk" => "Документ потрібно читати французькою. Зверніться по допомогу до закладу.",
        "ru" => "Документ нужно читать по-французски. Обратитесь за помощью в учебное заведение.",
        "zh" => "文件须以法语阅读。请向学校寻求帮助。",
        _ => "Document à lire en français ; demandez de l'aide à l'établissement.",
    }
}

/// Libellés des boutons, écrits d'avance.
pub struct LibellesTraduction {
    pub voir_original: &'static str,
    pub voir_traduction: &'static str,
    pub traduire: &'static str,
    pub en_cours: &'static str,
    pub signaler: &'static str,
}

pub fn libelles(langue: &str) -> LibellesTraduction {
    let [voir_original, voir_traduction, traduire, en_cours, signaler] = match langue {
        "en" => [
            "See the original",
            "See the translation",
            "Translate",
            "Translating…",
            "This translation is wrong",
        ],
        "ar" => [
            "عرض النص الأصلي",
            "عرض الترجمة",
            "ترجمة",
            "الترجمة جارية…",
            "هذه الترجمة خاطئة",
        ],
        "es" => [
            "Ver el original",
            "Ver la traducción",
            "Traducir",
            "Traduciendo…",
            "Esta traducción es errónea",
        ],
        "pt" => [
            "Ver o original",
            "Ver a tradução",
            "Traduzir",
            "A traduzir…",
            "Esta tradução está errada",
        ],
        "tr" => [
            "Aslını gör",
            "Çeviriyi gör",
            "Çevir",
            "Çevriliyor…",
            "Bu çeviri yanlış",
        ],
        "ro" => [
            "Vezi originalul",
            "Vezi traducerea",
            "Tradu",
            "Se traduce…",
            "Traducerea este greșită",
        ],
        "uk" => [
            "Показати оригінал",
            "Показати переклад",
            "Перекласти",
            "Перекладаємо…",
            "Переклад неправильний",
        ],
        "ru" => [
            "Показать оригинал",
            "Показать перевод",
            "Перевести",
            "Переводим…",
            "Перевод неверен",
        ],
        "zh" => ["查看原文", "查看译文", "翻译", "翻译中…", "译文有误"],
        _ => [
            "Voir l'original",
            "Voir la traduction",
            "Traduire",
            "Traduction en cours…",
            "Cette traduction est fausse",
        ],
    };
    LibellesTraduction {
        voir_original,
        voir_traduction,
        traduire,
        en_cours,
        signaler,
    }
}

/// Traduction d'un message pour le lecteur. Le corps du message reste toujours l'original.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraductionDto {
    /// Langue du lecteur.
    pub langue: String,
    /// `a_faire`, `en_cours`, `traduite`, `refusee`, `echec` ; `inutile` en réponse d'un `POST` (rien à montrer).
    pub etat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texte: Option<String>,
    /// Refus : `document` ou `non_traduit` (le détail n'est jamais dit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif: Option<String>,
    /// L'établissement demande la traduction automatique des derniers messages.
    #[serde(default)]
    pub automatique: bool,
}

/// `GET /messagerie/traduction/reglage`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageTraductionDto {
    pub actif: bool,
    pub automatique: bool,
    /// Traduire aussi les réponses des familles en écriture non latine.
    pub non_latin: bool,
    pub langues: Vec<String>,
    /// Conditions manquantes, en clair : tant qu'il en reste, rien ne part.
    pub manques: Vec<String>,
    /// Messages dont la traduction a été signalée fausse.
    pub signalees: i64,
}

/// `PUT /messagerie/traduction/reglage`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglageTraductionBody {
    pub actif: bool,
    pub automatique: bool,
    pub non_latin: bool,
    pub langues: Vec<String>,
}

/// `POST /ia/attestation-aipd` : attester (ou retirer l'attestation de) l'analyse d'impact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttestationAipdBody {
    pub attester: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_langue_a_sa_mention_et_ses_phrases() {
        for (l, _) in LANGUES_TRADUCTION.iter().skip(1) {
            assert_ne!(mention(l), mention("fr"), "{l}");
            assert_ne!(phrase_refus(l), phrase_refus("fr"), "{l}");
            assert_ne!(phrase_document(l), phrase_document("fr"), "{l}");
            assert_ne!(
                libelles(l).voir_original,
                libelles("fr").voir_original,
                "{l}"
            );
        }
        assert_eq!(langue_de_base("fa-AF"), "fa");
        assert_eq!(langue_de_base("zh_Hans"), "zh");
    }
}
