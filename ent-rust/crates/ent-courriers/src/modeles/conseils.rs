//! Conseils de classe, orientation et rencontres.

use super::{opt, req, tab};
use crate::{Domaine, Forme, Modele};

pub(super) const MODELES: &[Modele] = &[
    Modele {
        code: "convocation_conseil_classe",
        titre: "Convocation au conseil de classe",
        domaine: Domaine::Conseils,
        forme: Forme::Convocation,
        objet: "Conseil de classe de {classe}, {periode}",
        champs: &[
            req("classe", "Classe"),
            req("periode", "Période"),
            req("date", "Date"),
            req("heure", "Heure"),
            req("lieu", "Salle"),
            opt("president", "Présidence"),
            opt("qualite", "Au titre de"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Vous êtes convié au conseil de classe de {classe} pour la période {periode}.

= Date : {date}
= Heure : {heure}
= Salle : {lieu}
= Présidence : {president}
= Vous participez au titre de : {qualite}

Les échanges du conseil de classe, en particulier sur la situation de chaque élève, sont confidentiels.",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{date}", "{heure}", "confidentiels"],
        references: &["R421-50"],
        a_relire: None,
    },
    Modele {
        code: "pv_conseil_classe",
        titre: "Procès-verbal du conseil de classe",
        domaine: Domaine::Conseils,
        forme: Forme::Releve,
        objet: "",
        champs: &[
            req("classe", "Classe"),
            req("periode", "Période"),
            req("date", "Date"),
            req("president", "Présidence"),
            req("presents", "Présents"),
            opt("excuses", "Excusés"),
            opt("bilan", "Bilan général de la classe"),
            opt("delegues", "Intervention des délégués des élèves"),
            opt("parents", "Intervention des délégués des parents"),
        ],
        tables: &[tab("mentions", &["Mention", "Nombre d'élèves"])],
        corps: "= Classe : {classe}
= Période : {periode}
= Séance du : {date}
= Présidence : {president}
= Présents : {presents}
= Excusés : {excuses}

?bilan ## Bilan général de la classe
?bilan {bilan}

?delegues ## Délégués des élèves
?delegues {delegues}

?parents ## Délégués des parents
?parents {parents}

## Mentions

@table mentions",
        signatures: &["Le président", "Le professeur principal"],
        mentions_obligatoires: &[],
        references: &["R421-51"],
        a_relire: None,
    },
    Modele {
        code: "diplome_conseil",
        titre: "Distinction du conseil de classe",
        domaine: Domaine::Conseils,
        forme: Forme::Attestation,
        objet: "",
        champs: &[
            req("mention", "Mention"),
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("periode", "Période"),
            req("annee", "Année scolaire"),
            req("etablissement", "Établissement"),
        ],
        tables: &[],
        corps: "Le conseil de classe de l'établissement {etablissement} décerne la mention

> {mention}

à {eleve}, élève de {classe}, pour la période {periode} de l'année scolaire {annee}.

Toutes nos félicitations pour le travail accompli.",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{eleve}", "{mention}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "notification_orientation",
        titre: "Proposition et décision d'orientation",
        domaine: Domaine::Conseils,
        forme: Forme::Lettre,
        objet: "Orientation de {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("voeux", "Vœux de la famille"),
            req("avis", "Proposition du conseil de classe"),
            opt("decision", "Décision du chef d'établissement"),
            opt("motifs", "Motifs en cas de désaccord"),
            opt("delai_appel", "Date limite pour faire appel"),
            opt("conforme", "Décision conforme aux vœux"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

= Élève : {eleve}
= Classe : {classe}
= Vos vœux : {voeux}
= Proposition du conseil de classe : {avis}
= Décision du chef d'établissement : {decision}

?conforme La décision est conforme à votre demande.

?motifs ## Motifs de la décision
?motifs {motifs}

?delai_appel Si vous n'êtes pas d'accord avec cette décision, vous pouvez saisir la commission d'appel avant le {delai_appel}, soit dans les trois jours ouvrables suivant la réception de la présente notification.

--- Réponse de la famille
Orientation de {eleve}
☐ Nous acceptons la décision   ☐ Nous faisons appel
Date et signature :",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{voeux}", "{avis}"],
        references: &["L331-8", "D331-34", "D331-35"],
        a_relire: Some("Délais et voies d'appel à vérifier chaque année (D331-34, D331-35 et calendrier académique) ; dans le privé, commission d'appel propre à l'enseignement privé."),
    },
    Modele {
        code: "convocation_rencontre_parents",
        titre: "Rencontre parents-professeurs",
        domaine: Domaine::Conseils,
        forme: Forme::Convocation,
        objet: "Rencontre parents-professeurs de {classe}",
        champs: &[
            req("classe", "Classe"),
            req("date", "Date"),
            req("horaires", "Horaires"),
            req("lieu", "Lieu"),
            opt("eleve", "Élève"),
            opt("inscription", "Date limite de prise de rendez-vous"),
        ],
        tables: &[tab("rendez_vous", &["Heure", "Professeur", "Matière", "Salle"])],
        corps: "Madame, Monsieur,

Nous vous invitons à la rencontre entre les familles et les professeurs de {classe}.

= Date : {date}
= Horaires : {horaires}
= Lieu : {lieu}
= Élève : {eleve}

?inscription Prenez vos rendez-vous dans l'ENT avant le {inscription}.

## Vos rendez-vous

@table rendez_vous",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{date}", "{lieu}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "attestation_option",
        titre: "Attestation d'option ou de section",
        domaine: Domaine::Conseils,
        forme: Forme::Attestation,
        objet: "",
        champs: &[
            req("signataire", "Signataire"),
            req("fonction", "Fonction du signataire"),
            req("etablissement", "Établissement"),
            req("eleve", "Élève"),
            req("naissance", "Date de naissance"),
            req("option", "Option ou section"),
            req("annees", "Années suivies"),
            opt("horaire", "Horaire hebdomadaire"),
            opt("appreciation", "Appréciation"),
        ],
        tables: &[],
        corps: "Je, {signataire}, {fonction} de l'établissement {etablissement}, atteste que {eleve}, né(e) le {naissance}, a suivi l'enseignement « {option} » au cours de : {annees}.

= Horaire hebdomadaire : {horaire}
= Appréciation : {appreciation}

Attestation établie pour servir et valoir ce que de droit.",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{option}", "{eleve}"],
        references: &[],
        a_relire: None,
    },
];
