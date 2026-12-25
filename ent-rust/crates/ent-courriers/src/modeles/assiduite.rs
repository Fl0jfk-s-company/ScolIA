//! Assiduité. Références : code de l'éducation L131-8 (motifs légitimes, seuil de quatre
//! demi-journées dans le mois), R131-5 à R131-7 (dialogue, avertissement du directeur académique).

use super::{opt, req, tab};
use crate::{Domaine, Forme, Modele};

const RELIRE: Option<&str> = Some(
    "Rappel des obligations : vérifier la rédaction au regard de L131-8 et R131-5 à R131-7, et l'adapter pour un élève de plus de 16 ans (obligation de formation, plus d'obligation d'instruction).",
);

pub(super) const MODELES: &[Modele] = &[
    Modele {
        code: "avis_absence",
        titre: "Avis d'absence",
        domaine: Domaine::Assiduite,
        forme: Forme::Lettre,
        objet: "Absence de {eleve} à justifier",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            opt("delai", "Date limite de réponse"),
            opt("contact", "Contact de la vie scolaire"),
        ],
        tables: &[tab("absences", &["Date", "Créneau", "Cours"])],
        corps: "Madame, Monsieur,

{eleve}, élève de {classe}, a été noté absent aux cours suivants, sans que nous ayons reçu de motif :

@table absences

Merci de nous indiquer le motif de cette absence, depuis votre espace ENT ou par écrit, et de joindre un justificatif si vous en avez un.
?delai Nous attendons votre réponse avant le {delai}.

?contact La vie scolaire reste à votre disposition : {contact}.

--- Coupon réponse — absence de {eleve} ({classe})
Motif de l'absence :
Justificatif joint : oui / non
Date et signature :",
        signatures: &["Vie scolaire"],
        mentions_obligatoires: &["@table absences"],
        references: &["L131-8", "R131-5"],
        a_relire: None,
    },
    Modele {
        code: "relance_absences",
        titre: "Relance pour absences répétées",
        domaine: Domaine::Assiduite,
        forme: Forme::Lettre,
        objet: "Absences répétées de {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("periode", "Période observée"),
            req("demi_journees", "Demi-journées sans motif légitime"),
            opt("obligation", "Élève soumis à l'obligation d'instruction"),
            opt("delai", "Date limite de réponse"),
        ],
        tables: &[tab("absences", &["Date", "Créneau", "Motif reçu"])],
        corps: "Madame, Monsieur,

Sur la période {periode}, {eleve}, élève de {classe}, compte {demi_journees} demi-journée(s) d'absence sans motif légitime :

@table absences

?obligation La présence à tous les cours est obligatoire. Les seuls motifs légitimes prévus par la loi sont la maladie de l'enfant, la maladie transmissible ou contagieuse d'un membre de la famille, une réunion solennelle de famille, un empêchement causé par une difficulté accidentelle des transports et l'absence temporaire des personnes responsables lorsque l'enfant les suit (article L131-8 du code de l'éducation).

?obligation À partir de quatre demi-journées d'absence sans motif légitime dans le mois, l'établissement réunit les personnes concernées pour chercher avec vous les causes de ces absences et arrêter des mesures (article R131-7 du code de l'éducation). Si les absences persistent, le directeur académique des services de l'éducation nationale est saisi.

Nous souhaitons comprendre avec vous la cause de ces absences et trouver comment y remédier. Merci de prendre contact avec la vie scolaire.
?delai Nous vous remercions de le faire avant le {delai}.",
        signatures: &["Conseiller principal d'éducation", "Chef d'établissement"],
        mentions_obligatoires: &["L131-8"],
        references: &["L131-8", "R131-7"],
        a_relire: RELIRE,
    },
    Modele {
        code: "convocation_absenteisme",
        titre: "Convocation à un entretien pour absentéisme",
        domaine: Domaine::Assiduite,
        forme: Forme::Convocation,
        objet: "Assiduité de {eleve} : entretien",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("date", "Date"),
            req("heure", "Heure"),
            req("lieu", "Lieu"),
            req("interlocuteur", "Personne qui reçoit"),
            opt("demi_journees", "Demi-journées sans motif légitime"),
            opt("periode", "Période observée"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Vous êtes invités, avec {eleve}, élève de {classe}, à un entretien au sujet de son assiduité.

= Date : {date}
= Heure : {heure}
= Lieu : {lieu}
= Vous serez reçus par : {interlocuteur}
= Demi-journées sans motif légitime : {demi_journees}
= Période observée : {periode}

Cet entretien sert à comprendre les difficultés rencontrées et à chercher avec vous des solutions. Il ne s'agit pas d'une sanction. Si l'horaire ne vous convient pas, merci de nous le dire pour en fixer un autre.

--- Réponse à retourner à la vie scolaire
Entretien de {eleve} du {date} à {heure}
☐ Nous serons présents   ☐ Nous demandons un autre horaire :
Signature :",
        signatures: &["Conseiller principal d'éducation"],
        mentions_obligatoires: &["{date}", "{heure}", "{lieu}"],
        references: &["R131-6"],
        a_relire: None,
    },
    Modele {
        code: "convocation_commission_absenteisme",
        titre: "Convocation à la commission absentéisme",
        domaine: Domaine::Assiduite,
        forme: Forme::Convocation,
        objet: "Commission de suivi de l'assiduité",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("date", "Date"),
            req("heure", "Heure"),
            req("lieu", "Lieu"),
            req("membres", "Participants de l'établissement"),
            opt("demi_journees", "Demi-journées sans motif légitime"),
            opt("periode", "Période observée"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Malgré nos précédents échanges, les absences de {eleve}, élève de {classe}, se poursuivent. Vous êtes convoqués, avec votre enfant, devant la commission de suivi de l'assiduité.

= Date : {date}
= Heure : {heure}
= Lieu : {lieu}
= Participants de l'établissement : {membres}
= Demi-journées sans motif légitime : {demi_journees}
= Période observée : {periode}

La commission recherche avec vous les causes de ces absences et arrête les mesures d'accompagnement : aménagement, suivi par un adulte référent, aide d'un professionnel, engagement écrit. Vous pouvez vous faire accompagner par une personne de votre choix et apporter tout document utile.

--- Réponse à retourner à l'établissement
Commission du {date} à {heure} pour {eleve}
☐ Nous serons présents   ☐ Nous ne pourrons pas venir, motif :
Signature :",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{date}", "{heure}", "{lieu}"],
        references: &["R131-7"],
        a_relire: RELIRE,
    },
    Modele {
        code: "fiche_signalement_absenteisme",
        titre: "Fiche de signalement d'absentéisme",
        domaine: Domaine::Assiduite,
        forme: Forme::Releve,
        objet: "Signalement d'absentéisme au directeur académique",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("naissance", "Date de naissance"),
            req("responsables", "Personnes responsables et adresses"),
            req("periode", "Période observée"),
            req("demi_journees", "Demi-journées sans motif légitime"),
            opt("ine", "Identifiant national (INE)"),
            opt("motifs", "Motifs invoqués par la famille"),
            opt("observations", "Observations"),
        ],
        tables: &[
            tab("absences", &["Date", "Créneau", "Motif reçu"]),
            tab("demarches", &["Date", "Démarche", "Suite"]),
        ],
        corps: "= Élève : {eleve}
= Né(e) le : {naissance}
= INE : {ine}
= Classe : {classe}
= Personnes responsables : {responsables}
= Période observée : {periode}
= Demi-journées sans motif légitime : {demi_journees}

## Absences

@table absences

## Démarches engagées par l'établissement

@table demarches

?motifs ## Motifs invoqués par la famille
?motifs {motifs}

?observations ## Observations
?observations {observations}",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["@table absences", "@table demarches"],
        references: &["L131-8", "R131-7"],
        a_relire: Some("Comparer les rubriques au formulaire demandé par la direction académique du département."),
    },
    Modele {
        code: "releve_absences",
        titre: "Relevé d'absences et de retards",
        domaine: Domaine::Assiduite,
        forme: Forme::Releve,
        objet: "",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("periode", "Période"),
            opt("total_absences", "Demi-journées d'absence"),
            opt("total_injustifiees", "dont sans motif légitime"),
            opt("total_retards", "Retards"),
        ],
        tables: &[
            tab("absences", &["Date", "Créneau", "Motif", "Justifiée"]),
            tab("retards", &["Date", "Heure", "Minutes", "Motif"]),
        ],
        corps: "= Élève : {eleve}
= Classe : {classe}
= Période : {periode}
= Demi-journées d'absence : {total_absences}
= dont sans motif légitime : {total_injustifiees}
= Retards : {total_retards}

## Absences

@table absences

## Retards

@table retards",
        signatures: &["Vie scolaire"],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "courrier_retards",
        titre: "Retards répétés",
        domaine: Domaine::Assiduite,
        forme: Forme::Lettre,
        objet: "Retards répétés de {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("periode", "Période observée"),
            req("nombre", "Nombre de retards"),
        ],
        tables: &[tab("retards", &["Date", "Heure", "Minutes", "Motif"])],
        corps: "Madame, Monsieur,

{eleve}, élève de {classe}, a cumulé {nombre} retard(s) sur la période {periode} :

@table retards

La ponctualité fait partie des obligations fixées par le règlement intérieur : un retard prive l'élève d'une partie du cours et dérange la classe. Nous vous remercions d'en parler avec votre enfant et de nous signaler toute difficulté durable, en particulier de transport.",
        signatures: &["Conseiller principal d'éducation"],
        mentions_obligatoires: &["@table retards"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "attestation_assiduite",
        titre: "Attestation d'assiduité",
        domaine: Domaine::Assiduite,
        forme: Forme::Attestation,
        objet: "",
        champs: &[
            req("etablissement", "Établissement"),
            req("signataire", "Signataire"),
            req("fonction", "Fonction du signataire"),
            req("eleve", "Élève"),
            req("naissance", "Date de naissance"),
            req("classe", "Classe"),
            req("periode", "Période"),
            opt("total_injustifiees", "Demi-journées sans motif légitime"),
            opt("assidu", "Aucune absence injustifiée"),
        ],
        tables: &[],
        corps: "Je, {signataire}, {fonction} de l'établissement {etablissement}, atteste que {eleve}, né(e) le {naissance}, inscrit(e) en {classe}, a suivi sa scolarité dans notre établissement sur la période {periode}.

?assidu Aucune absence sans motif légitime n'a été relevée sur cette période.

?total_injustifiees Sur cette période, {total_injustifiees} demi-journée(s) d'absence sans motif légitime ont été relevées.

Attestation établie à la demande de l'intéressé(e) pour servir et valoir ce que de droit.",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{eleve}", "{periode}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "engagement_assiduite",
        titre: "Engagement d'assiduité",
        domaine: Domaine::Assiduite,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("objectifs", "Objectifs"),
            opt("aides", "Aide apportée par l'établissement"),
            opt("referent", "Adulte référent"),
            req("debut", "Début"),
            req("bilan", "Date du bilan"),
        ],
        tables: &[],
        corps: "= Élève : {eleve}
= Classe : {classe}
= Adulte référent : {referent}
= Du : {debut}
= Bilan prévu le : {bilan}

## Ce que l'élève s'engage à faire

{objectifs}

?aides ## Ce que l'établissement met en place
?aides {aides}

## Engagement de la famille

La famille veille à la présence de l'élève, prévient la vie scolaire de toute absence le jour même et transmet les justificatifs.

Cet engagement est un outil éducatif : il n'est pas une sanction et n'entre pas au dossier disciplinaire.",
        signatures: &["L'élève", "La famille", "L'établissement"],
        mentions_obligatoires: &["{objectifs}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "billet",
        titre: "Billet de vie scolaire",
        domaine: Domaine::Assiduite,
        forme: Forme::Formulaire,
        objet: "",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("nature", "Retard, retour d'absence ou sortie"),
            req("date", "Date"),
            req("heure", "Heure"),
            opt("motif", "Motif"),
            opt("accompagnant", "Personne qui vient chercher l'élève"),
        ],
        tables: &[],
        corps: "= Élève : {eleve}
= Classe : {classe}
= Billet : {nature}
= Date : {date}
= Heure : {heure}
= Motif : {motif}
= Remis à : {accompagnant}

À présenter au professeur en entrant en classe ou à l'accueil en sortant.",
        signatures: &["Vie scolaire"],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
];
