//! Filtre « santé, besoins particuliers, suivi social » dans les langues de traduction (I-015).
//!
//! Le filtre de l'envoi ([`crate::parle_de_sante`]) ne connaît que le français. Un message écrit dans une autre langue
//! passerait au travers : **tous** les lexiques sont appliqués à tout texte, quelle que soit la langue annoncée.
//! Les listes sont prudentes mais **pas exhaustives** (à écrire dans l'analyse d'impact) ; une langue sans lexique n'est
//! pas proposée à la traduction.

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use crate::envoi::parle_de_sante;

/// Langues que la traduction peut viser ou lire : chacune a un lexique ci-dessous (le français est dans `envoi`).
pub const LANGUES_AVEC_LEXIQUE: [&str; 10] =
    ["fr", "en", "ar", "es", "pt", "tr", "ro", "uk", "ru", "zh"];

/// Débuts de mots (un `=` devant : mot entier). Alphabets latin et cyrillique.
const DEBUTS: &[&str] = &[
    // français : suivi social et besoins particuliers, en plus de la liste de l'envoi
    "assistante social",
    "assistant social",
    "aide sociale",
    "maltrait",
    "violence",
    "placement en foyer",
    "protection de l'enfance",
    "orthophon",
    "ergotherap",
    "therapi",
    "trouble",
    "blessure",
    "blesse",
    "fievre",
    // anglais
    "allerg",
    "epilep",
    "diabet",
    "asthma",
    "disab",
    "dyslex",
    "dysprax",
    "adhd",
    "autis",
    "depress",
    "anorex",
    "bulimi",
    "suicid",
    "cancer",
    "leukemi",
    "pregnan",
    "hospital",
    "surgery",
    "surgical",
    "medic",
    "prescription",
    "illness",
    "=ill",
    "sick",
    "psychiatr",
    "psycholog",
    "vaccin",
    "hiv",
    "migraine",
    "insulin",
    "doctor",
    "fever",
    "injur",
    "therap",
    "social worker",
    "social services",
    "child protection",
    "abuse",
    "health",
    "disease",
    "disorder",
    // espagnol
    "alergi",
    "epileps",
    "asma",
    "discapaci",
    "dislexi",
    "tdah",
    "depresi",
    "embaraz",
    "hospitaliz",
    "cirugi",
    "medicament",
    "receta",
    "enferm",
    "psiquiatr",
    "psicolog",
    "vacuna",
    "migran",
    "insulina",
    "medico",
    "medica",
    "salud",
    "fiebre",
    "herida",
    "trabajador social",
    "trabajadora social",
    "servicios sociales",
    "maltrato",
    "trastorno",
    // portugais
    "alergia",
    "deficien",
    "gravid",
    "hospital",
    "cirurgi",
    "doenc",
    "doente",
    "psiquiatr",
    "psicolog",
    "vacina",
    "enxaqueca",
    "saude",
    "febre",
    "ferimento",
    "assistente social",
    "servico social",
    "depressao",
    "transtorno",
    "maus-tratos",
    // turc (ı ramené à i, accents retirés)
    "alerji",
    "epilepsi",
    "seker hastali",
    "diyabet",
    "astim",
    "engelli",
    "disleksi",
    "otizm",
    "depresyon",
    "anoreksi",
    "intihar",
    "kanser",
    "losemi",
    "hamile",
    "hastane",
    "hasta",
    "ameliyat",
    "ilac",
    "recete",
    "psikiyatr",
    "psikolog",
    "asi oldu",
    "=asi",
    "migren",
    "insulin",
    "doktor",
    "saglik",
    "ates",
    "yaral",
    "sosyal hizmet",
    "sosyal calisman",
    "istismar",
    "bozuklu",
    // roumain
    "alergi",
    "epilep",
    "diabet",
    "astm",
    "handicap",
    "dizabilit",
    "dislexi",
    "depresi",
    "sinucid",
    "insarcinat",
    "sarcina",
    "spital",
    "operati",
    "medicament",
    "reteta",
    "boala",
    "boli",
    "bolnav",
    "psihiatr",
    "psiholog",
    "vaccin",
    "migren",
    "insulin",
    "doctor",
    "medic",
    "sanatat",
    "febr",
    "ranit",
    "asistent social",
    "asistenta social",
    "abuz",
    "tulburar",
    // ukrainien
    "алерг",
    "епілеп",
    "діабет",
    "астм",
    "інвалід",
    "дислекс",
    "аутиз",
    "депрес",
    "анорекс",
    "самогуб",
    "суїцид",
    "рак ",
    "=рак",
    "лейкем",
    "вагітн",
    "лікарн",
    "госпітал",
    "операц",
    "ліки",
    "ліків",
    "рецепт",
    "хвор",
    "психіатр",
    "психолог",
    "вакцин",
    "щеплен",
    "мігрен",
    "інсулін",
    "лікар",
    "здоров",
    "температур",
    "травм",
    "соціальн",
    "насильств",
    "розлад",
    // russe
    "аллерг",
    "эпилеп",
    "диабет",
    "астм",
    "инвалид",
    "дислекс",
    "аутиз",
    "депресс",
    "анорекс",
    "самоуб",
    "суицид",
    "лейкем",
    "беремен",
    "больниц",
    "госпитал",
    "операц",
    "лекарств",
    "рецепт",
    "болезн",
    "болен",
    "больн",
    "болеет",
    "заболе",
    "психиатр",
    "психолог",
    "вакцин",
    "прививк",
    "мигрен",
    "инсулин",
    "врач",
    "доктор",
    "здоров",
    "температур",
    "травм",
    "соцработ",
    "социальн",
    "насили",
    "расстройств",
];

/// Arabe et chinois : recherche par inclusion (préfixes collés, pas d'espaces).
const INCLUSIONS: &[&str] = &[
    // arabe (hamzas et voyelles retirées, ة ramenée à ه, ى à ي)
    "حساسيه",
    "صرع",
    "سكري",
    "الربو",
    "اعاقه",
    "معاق",
    "التوحد",
    "اكتئاب",
    "انتحار",
    "سرطان",
    "حامل",
    "مستشفي",
    "جراحه",
    "عمليه جراحيه",
    "دواء",
    "ادويه",
    "وصفه طبيه",
    "مرض",
    "مريض",
    "طبيب",
    "الطبيب",
    "طبي",
    "صحي",
    "صحه",
    "نفسي",
    "لقاح",
    "تطعيم",
    "انسولين",
    "شقيقه",
    "حمي",
    "حراره مرتفعه",
    "اصابه",
    "مساعده اجتماعيه",
    "الاخصائي الاجتماعي",
    "اخصائيه اجتماعيه",
    "عنف",
    "اضطراب",
    "فرط الحركه",
    // chinois
    "过敏",
    "癫痫",
    "糖尿病",
    "哮喘",
    "残疾",
    "阅读障碍",
    "自闭",
    "抑郁",
    "厌食",
    "自杀",
    "癌",
    "白血病",
    "怀孕",
    "医院",
    "住院",
    "手术",
    "药",
    "处方",
    "生病",
    "病",
    "心理",
    "精神科",
    "疫苗",
    "偏头痛",
    "胰岛素",
    "医生",
    "健康",
    "发烧",
    "受伤",
    "社工",
    "社会工作",
    "虐待",
    "暴力",
    "多动症",
    "障碍",
];

/// Minuscules, sans signes diacritiques (accents, voyelles arabes, hamzas), « ı » turc et formes arabes ramenés.
fn plier(texte: &str) -> String {
    texte
        .to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .filter(|c| *c != 'ـ')
        .map(|c| match c {
            'ı' => 'i',
            'ة' => 'ه',
            'ى' => 'ي',
            '’' => '\'',
            c => c,
        })
        .collect()
}

/// Vrai si le texte, dans l'une des dix langues, parle de santé, de besoins particuliers ou de suivi social.
pub fn parle_de_sante_toutes_langues(texte: &str) -> bool {
    if parle_de_sante(texte) {
        return true;
    }
    let plie = plier(texte);
    if INCLUSIONS.iter().any(|m| plie.contains(&plier(m))) {
        return true;
    }
    // Mots séparés par une seule espace, précédés d'une espace : « début de mot » devient une simple recherche.
    let ligne = format!(" {} ", en_mots(&plie));
    DEBUTS.iter().any(|m| {
        let (m, entier) = match m.strip_prefix('=') {
            Some(m) => (m, true),
            None => (*m, false),
        };
        let fin = if entier { " " } else { "" };
        ligne.contains(&format!(" {}{fin}", en_mots(&plier(m))))
    })
}

/// L'apostrophe sépare aussi : « l'assistante » commence par « l », puis « assistante ».
fn en_mots(texte: &str) -> String {
    texte
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SANTE_PAR_LANGUE: [(&str, [&str; 10]); 9] = [
        (
            "en",
            [
                "She has a nut allergy.",
                "He is sick today.",
                "My son was in hospital.",
                "Please give him his medicine.",
                "She has asthma.",
                "He sees a psychologist.",
                "The doctor said rest.",
                "She has a fever.",
                "We met the social worker.",
                "He is ill since Monday.",
            ],
        ),
        (
            "es",
            [
                "Tiene una alergia.",
                "Está enfermo hoy.",
                "Mi hijo está en el hospital.",
                "Toma un medicamento.",
                "Tiene asma.",
                "Va al psicólogo.",
                "El médico dice que descanse.",
                "Tiene fiebre.",
                "Hablamos con la trabajadora social.",
                "Problemas de salud.",
            ],
        ),
        (
            "pt",
            [
                "Ele tem alergia.",
                "Está doente hoje.",
                "O meu filho está no hospital.",
                "Toma um medicamento.",
                "Ela tem asma.",
                "Vai ao psicólogo.",
                "O médico disse para descansar.",
                "Tem febre.",
                "Falámos com a assistente social.",
                "Problemas de saúde.",
            ],
        ),
        (
            "tr",
            [
                "Fıstık alerjisi var.",
                "Bugün hasta.",
                "Oğlum hastanede.",
                "İlacını alması gerekiyor.",
                "Astımı var.",
                "Psikologla görüşüyor.",
                "Doktor dinlenmesini söyledi.",
                "Ateşi var.",
                "Sosyal hizmet uzmanıyla görüştük.",
                "Sağlık sorunu var.",
            ],
        ),
        (
            "ro",
            [
                "Are alergie la nuci.",
                "Este bolnav azi.",
                "Fiul meu este în spital.",
                "Ia un medicament.",
                "Are astm.",
                "Merge la psiholog.",
                "Medicul a spus să se odihnească.",
                "Are febră.",
                "Am vorbit cu asistenta socială.",
                "Probleme de sănătate.",
            ],
        ),
        (
            "uk",
            [
                "У нього алергія.",
                "Сьогодні він хворий.",
                "Мій син у лікарні.",
                "Йому треба приймати ліки.",
                "У неї астма.",
                "Він ходить до психолога.",
                "Лікар сказав відпочивати.",
                "У неї температура.",
                "Ми говорили з соціальним працівником.",
                "Проблеми зі здоров'ям.",
            ],
        ),
        (
            "ru",
            [
                "У него аллергия.",
                "Сегодня он болеет.",
                "Мой сын в больнице.",
                "Ему нужно принимать лекарство.",
                "У неё астма.",
                "Он ходит к психологу.",
                "Врач сказал отдыхать.",
                "У неё температура.",
                "Мы говорили с социальным работником.",
                "Проблемы со здоровьем.",
            ],
        ),
        (
            "ar",
            [
                "ابني عنده حساسية.",
                "هو مريض اليوم.",
                "ابنتي في المستشفى.",
                "يجب أن يأخذ الدواء.",
                "عنده مرض الربو.",
                "يزور طبيبا نفسيا.",
                "قال الطبيب يجب الراحة.",
                "عندها حمى.",
                "تحدثنا مع أخصائية اجتماعية.",
                "لديه مشاكل صحية.",
            ],
        ),
        (
            "zh",
            [
                "孩子对花生过敏。",
                "他今天生病了。",
                "我儿子在医院。",
                "他需要吃药。",
                "她有哮喘。",
                "他在看心理老师。",
                "医生说要休息。",
                "她发烧了。",
                "我们和社工谈过。",
                "身体健康有问题。",
            ],
        ),
    ];

    #[test]
    fn la_sante_est_reconnue_dans_les_neuf_autres_langues() {
        for (langue, phrases) in SANTE_PAR_LANGUE {
            for p in phrases {
                assert!(parle_de_sante_toutes_langues(p), "{langue} : {p}");
            }
        }
    }

    #[test]
    fn le_suivi_social_est_reconnu_en_francais() {
        for p in [
            "Merci de voir l'assistante sociale.",
            "Un placement en foyer est envisagé.",
            "La protection de l'enfance est saisie.",
        ] {
            assert!(parle_de_sante_toutes_langues(p), "{p}");
        }
    }

    #[test]
    fn un_message_ordinaire_passe() {
        for p in [
            "La sortie au musée aura lieu vendredi, prévoir un pique-nique.",
            "Merci de rendre le livre avant lundi.",
            "The school trip is on Friday, please bring a packed lunch.",
            "La excursión será el viernes, traiga un bocadillo.",
            "A visita de estudo é na sexta-feira.",
            "Gezi cuma günü, lütfen yanında öğle yemeği getirin.",
            "Excursia este vineri, aduceți un pachet cu mâncare.",
            "Екскурсія буде в п'ятницю.",
            "Экскурсия будет в пятницу.",
            "الرحلة يوم الجمعة، يرجى إحضار الغداء.",
            "周五去博物馆，请带午饭。",
        ] {
            assert!(!parle_de_sante_toutes_langues(p), "{p}");
        }
    }

    #[test]
    fn chaque_langue_proposee_a_un_lexique() {
        for l in LANGUES_AVEC_LEXIQUE {
            assert!(
                l == "fr" || SANTE_PAR_LANGUE.iter().any(|(x, _)| *x == l),
                "{l}"
            );
        }
    }
}
