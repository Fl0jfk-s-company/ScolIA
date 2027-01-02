//! Modèles de référentiels fournis (CMP-108) : un **point de départ modifiable**, que l’établissement reprend dans un brouillon puis
//! complète (les attendus évalués, ou « items », restent les siens).
//!
//! Les intitulés sont les titres des programmes officiels cités par chaque modèle (domaines puis sous-parties ou compétences),
//! relevés le 30 décembre 2026 sur education.gouv.fr et eduscol.education.gouv.fr par un outil d’extraction : à relire sur le
//! texte avant un usage officiel. Rien n’est reconstitué de mémoire. Non fournis, faute de texte lisible en entier : sciences et
//! technologie du cycle 3, enseignements artistiques, enseignement moral et civique, et au cycle 4 les mathématiques de 4e et 3e,
//! l’histoire-géographie, la physique-chimie, les SVT, l’EPS, les arts, ainsi que le programme 2025 de langues de 5e.

pub struct Modele {
    pub cle: &'static str,
    pub titre: &'static str,
    /// Texte officiel et version.
    pub source: &'static str,
    /// (domaine, sous-parties ou compétences).
    blocs: &'static [(&'static str, &'static [&'static str])],
}

impl Modele {
    /// Les lignes au format de la saisie collée : nature ; code ; libellé ; code du parent ; composante.
    pub fn lignes(&self) -> String {
        let mut l = String::new();
        for (i, (bloc, sous)) in self.blocs.iter().enumerate() {
            let code = format!("B{}", i + 1);
            l.push_str(&format!("bloc ; {code} ; {bloc}\n"));
            for (j, s) in sous.iter().enumerate() {
                l.push_str(&format!("competence ; {code}.{} ; {s} ; {code}\n", j + 1));
            }
        }
        l
    }
}

pub const MODELES: &[Modele] = &[
    Modele {
        cle: "francais-c3",
        titre: "Français, cycle 3",
        source: "Programme de français du cycle 3, Bulletin officiel n° 16 du 17 avril 2025. Vérifiez la version suivie par chaque classe (CM2 et 6e peuvent suivre encore le texte précédent).",
        blocs: &[
            ("Lecture", &["Lire avec fluidité", "Lire à voix haute avec expressivité", "Lire et comprendre seul des textes, des documents et des images", "Lire et comprendre des textes, des documents et des images pour apprendre dans toutes les disciplines", "Lire une œuvre et se l’approprier", "Culture littéraire et artistique"]),
            ("Écriture", &["Écrire à la main de manière fluide et efficace", "Écrire pour réfléchir, apprendre et mémoriser", "Produire des écrits variés"]),
            ("Oral", &["Écouter pour comprendre", "Dire pour être compris dans toutes les disciplines", "Participer à des échanges verbaux"]),
            ("Vocabulaire", &["Enrichir son vocabulaire dans toutes les disciplines", "Établir des relations entre les mots", "Réemployer le vocabulaire étudié", "Mémoriser l’orthographe des mots"]),
            ("Grammaire et orthographe grammaticale", &["Identifier les constituants d’une phrase simple", "Se repérer dans la phrase complexe", "Acquérir l’orthographe grammaticale"]),
        ],
    },
    Modele {
        cle: "maths-c3",
        titre: "Mathématiques, cycle 3",
        source: "Programme de mathématiques du cycle 3, Bulletin officiel n° 16 du 17 avril 2025. Vérifiez la version suivie par chaque classe (CM2 et 6e peuvent suivre encore le texte précédent).",
        blocs: &[
            ("Compétences mathématiques", &["Chercher", "Modéliser", "Représenter", "Calculer", "Raisonner", "Communiquer"]),
            ("Nombres, calcul et résolution de problèmes", &["Les nombres entiers", "Les fractions", "Les nombres décimaux", "Le calcul mental", "Les quatre opérations", "La résolution de problèmes", "Algèbre"]),
            ("Grandeurs et mesures", &["Les longueurs", "Les masses", "Les contenances", "Les aires", "Les volumes", "Les angles", "Le repérage dans le temps et les durées"]),
            ("Espace et géométrie", &["La géométrie plane", "Les solides", "Le repérage dans l’espace", "Déplacements dans l’espace", "Étude de configurations planes", "La vision dans l’espace"]),
            ("Organisation et gestion de données et probabilités", &["Organisation et gestion de données", "Les probabilités"]),
            ("Proportionnalité", &[]),
            ("Initiation à la pensée informatique", &[]),
        ],
    },
    Modele {
        cle: "francais-c4-2026",
        titre: "Français, cycle 4 (programme 2026)",
        source: "Arrêté du 18 février 2026, Bulletin officiel n° 10 du 5 mars 2026. Entre en vigueur en 5e à la rentrée 2026, en 4e en 2027, en 3e en 2028.",
        blocs: &[
            ("Lecture", &["Comprendre, interpréter, apprécier", "Lire à voix haute, seul ou à plusieurs", "Appréhender une œuvre dans des contextes artistiques variés", "Acquérir, structurer et mobiliser des connaissances littéraires et culturelles"]),
            ("Culture littéraire et artistique", &["Cinquième. Éprouver, expérimenter : la découverte de soi, d'autrui et du monde", "Quatrième. Rêver, délibérer, développer son jugement : en quête de valeurs et de vérité", "Troisième. S'affirmer, s'émanciper : l'engagement humaniste"]),
            ("Écriture", &["Écrire pour réfléchir, apprendre et mémoriser", "Écrire des textes d'invention et de réflexion pour soi et pour autrui", "Évaluer son écrit et savoir le faire évoluer"]),
            ("Oral", &["Prendre la parole, communiquer et interagir", "Écouter, comprendre et interpréter", "Dire, lire, jouer un texte"]),
            ("Vocabulaire et orthographe lexicale", &["Enrichir son vocabulaire", "Identifier les types de relations entre les mots", "Réemployer son lexique et jouer avec les mots", "Comprendre la formation des mots", "Écrire avec justesse (orthographe)"]),
            ("Grammaire et orthographe grammaticale", &["Comprendre et expliquer le fonctionnement d'une phrase", "Comprendre ce qu'est une phrase pour mieux lire et mieux écrire", "Connaitre les différents constituants d'une phrase", "Distinguer et employer à bon escient grammaire de l'écrit et grammaire de l'oral", "Distinguer les registres de langue et ajuster ses choix au contexte", "Analyser et employer des paroles rapportées", "Approfondir sa maitrise des formes conjuguées du verbe et leur emploi", "Maitriser la composition des formes verbales pour identifier un temps et le conjuguer", "Maitriser l'emploi des temps et des modes", "Savoir accorder les mots dans la phrase et expliquer ses choix"]),
        ],
    },
    Modele {
        cle: "francais-c4-2020",
        titre: "Français, 4e et 3e (programme 2020)",
        source: "Programme du cycle 4 en vigueur à la rentrée 2020, Bulletin officiel n° 31 du 30 juillet 2020. En 2026-2027 il s’applique encore en 4e et en 3e.",
        blocs: &[
            ("Compétences travaillées", &["Comprendre et s'exprimer à l'oral", "Lire", "Écrire", "Comprendre le fonctionnement de la langue", "Acquérir des éléments de culture littéraire et artistique"]),
        ],
    },
    Modele {
        cle: "maths-c4-2026",
        titre: "Mathématiques, cycle 4 (programme 2026)",
        source: "Arrêté du 18 février 2026, Bulletin officiel n° 10 du 5 mars 2026. Entre en vigueur en 5e à la rentrée 2026, en 4e en 2027, en 3e en 2028.",
        blocs: &[
            ("Compétences mathématiques", &["Chercher", "Modéliser", "Représenter", "Raisonner", "Calculer", "Communiquer"]),
            ("Nombres et calculs", &["Opérations", "Nombres relatifs", "Nombres rationnels", "Puissances", "Calcul littéral et algébrique", "Racine carrée", "Multiples et diviseurs"]),
            ("Espace et géométrie", &["Repérage sur une droite et dans le plan", "Représentation de l'espace", "Transformations", "Angles", "Triangles", "Parallélogrammes", "Parallélogrammes et translations", "Translations et vecteurs"]),
            ("Organisation et gestion de données et probabilités", &["Statistiques", "Probabilités"]),
            ("Proportionnalité, fonctions", &["Proportionnalité", "Fonctions"]),
            ("La pensée informatique", &[]),
        ],
    },
    Modele {
        cle: "lv-c3-cm",
        titre: "Langues vivantes, CM1 et CM2",
        source: "Programme de langues vivantes étrangères et régionales pour les classes de cours moyen, Bulletin officiel n° 12 du 19 mars 2026.",
        blocs: &[
            ("Activités langagières", &["Compréhension de l'oral : écouter et comprendre (CO)", "Expression orale en continu : parler en continu (EOC)", "Expression orale en interaction : réagir et dialoguer (EOI)", "Compréhension de l'écrit : lire et comprendre (CE)", "Expression écrite : écrire et réagir à l'écrit (EE)", "Médiation (M)"]),
        ],
    },
    Modele {
        cle: "lv-c4-2020",
        titre: "Langues vivantes, 4e et 3e (programme 2020)",
        source: "Programme du cycle 4 en vigueur à la rentrée 2020, Bulletin officiel n° 31 du 30 juillet 2020. En 2026-2027 il s’applique encore en 4e et en 3e.",
        blocs: &[
            ("Compétences travaillées", &["Écouter et comprendre", "Lire", "Parler en continu", "Écrire", "Réagir et dialoguer", "Découvrir les aspects culturels d'une langue vivante étrangère et régionale"]),
        ],
    },
    Modele {
        cle: "histoire-geo-c3",
        titre: "Histoire et géographie, cycle 3",
        source: "Programme d’histoire-géographie du cycle 3, Bulletin officiel n° 22 du 28 mai 2026. Vérifiez la version suivie par chaque classe.",
        blocs: &[
            ("Compétences travaillées", &["Se repérer dans le temps et l’espace", "S’initier à la démarche historique et géographique", "Maitriser différentes manières de décrire et d’expliquer la réalité du passé et du présent"]),
            ("Histoire, CM1", &["La vie quotidienne au Moyen Âge (XIe-XIIIe siècles)", "La monarchie en France (XVIe-XVIIe siècles)", "Explorations et conquêtes par les Européens du XVe au XVIIe siècle", "1789, une année révolutionnaire en France"]),
            ("Histoire, CM2", &["De la République à l’Empire (1792-1815)", "Vers une France républicaine : la IIe République (1848-1852) et la IIIe République de 1870 à 1914", "L’âge industriel en France au XIXe siècle", "La France dans la Première Guerre mondiale (1914-1918)", "La France pendant la Seconde Guerre mondiale (1939-1945)", "La France depuis 1945 : 80 ans de transformations"]),
            ("Histoire, 6e", &["Se repérer dans le temps", "Du Paléolithique au Néolithique : des chasseurs-cueilleurs aux premiers cultivateurs-éleveurs de l’humanité", "Des sociétés, des États, des dieux (IVe-Ier millénaire av. J.-C.) : Proche-Orient et Égypte pharaonique", "Le monde grec : des cités-États aux conquêtes d’Alexandre le Grand", "Les mondes celtes, des sociétés en relation avec les mondes méditerranéens"]),
            ("Géographie, CM1", &["Se nourrir", "Les inégalités dans le monde", "Se déplacer", "Communiquer dans le monde avec Internet"]),
            ("Géographie, CM2", &["L’organisation du territoire français", "Les usages de l’eau douce en France", "L’Union européenne"]),
            ("Géographie, 6e", &["Je me repère à la surface de la Terre", "Le peuplement de la Terre", "Habiter une métropole", "Habiter un espace soumis à des contraintes naturelles", "Habiter un espace exposé aux risques dans le contexte du dérèglement climatique"]),
        ],
    },
    Modele {
        cle: "eps-c3",
        titre: "Éducation physique et sportive, cycle 3",
        source: "Programme d’éducation physique et sportive du cycle 3, Bulletin officiel n° 22 du 28 mai 2026. Vérifiez la version suivie par chaque classe.",
        blocs: &[
            ("Cours moyen", &["Se déplacer pour agir dans l’espace et sur une durée", "Construire des équilibres pour s’adapter à des environnements inhabituels", "S'exprimer avec son corps, pour éprouver et partager des émotions", "Coopérer et s’opposer pour apprendre à jouer en respectant les règles et les autres"]),
            ("Sixième", &["Produire une performance optimale mesurable", "S’engager en sécurité et adapter son déplacement aux caractéristiques d’un environnement inhabituel", "Composer et réaliser une prestation corporelle destinée à être jugée ou appréciée", "Conduire et maitriser une confrontation collective ou interindividuelle pour coopérer et rechercher la victoire"]),
        ],
    },
    Modele {
        cle: "technologie-c4",
        titre: "Technologie, cycle 4",
        source: "Programme de technologie du cycle 4, Bulletin officiel n° 9 du 29 février 2024.",
        blocs: &[
            ("Les objets et les systèmes techniques : leurs usages et leurs interactions à découvrir et à analyser", &["Décrire les liens entre usages et évolutions technologiques des objets et des systèmes techniques", "Décrire les interactions entre un objet ou un système technique, son environnement et les utilisateurs", "Caractériser et choisir un objet ou un système technique selon différents critères"]),
            ("Structure, fonctionnement, comportement : des objets et des systèmes techniques à comprendre", &["Décrire et caractériser l’organisation interne d’un objet ou d’un système technique et ses échanges avec son environnement (énergies, données)", "Identifier un dysfonctionnement d’un objet technique et y remédier", "Comprendre et modifier un programme associé à une fonctionnalité d’un objet ou d’un système technique"]),
            ("Création, conception, réalisation, innovations : des objets à concevoir et à réaliser", &["Imaginer, concevoir et réaliser une ou des solutions en réponse à un besoin, à des exigences (de développement durable, par exemple) ou à la nécessité d’améliorations dans une démarche de créativité", "Valider les solutions techniques par des simulations ou par des protocoles de tests", "Concevoir, écrire, tester et mettre au point un programme"]),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::competences::modele::lignes_import;

    #[test]
    fn chaque_modele_se_reprend_tel_quel() {
        let mut cles = std::collections::HashSet::new();
        for m in MODELES {
            assert!(cles.insert(m.cle), "clé en double : {}", m.cle);
            assert!(
                m.source.contains("Bulletin officiel"),
                "source absente : {}",
                m.cle
            );
            let attendu: usize = m.blocs.iter().map(|(_, s)| 1 + s.len()).sum();
            let lignes =
                lignes_import(&m.lignes(), &[]).unwrap_or_else(|e| panic!("{} : {e}", m.cle));
            assert_eq!(lignes.len(), attendu, "{}", m.cle);
        }
    }
}
