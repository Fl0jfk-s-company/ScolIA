//! Punitions, commission éducative et suites. Les pièces de la procédure disciplinaire
//! (information préalable, convocation au conseil, notification, mesure conservatoire,
//! procès-verbal) sont écrites et figées par `ent-discipline` : elles sont imprimées telles
//! qu'elles ont été émises, jamais recomposées ici.
//! Références : R511-13 (sanctions, punitions, mesures), R511-19-1 (commission éducative).

use super::{opt, req, tab};
use crate::{Domaine, Forme, Modele};

pub(super) const MODELES: &[Modele] = &[
    Modele {
        code: "convocation_commission_educative",
        titre: "Convocation à la commission éducative",
        domaine: Domaine::Discipline,
        forme: Forme::Convocation,
        objet: "Commission éducative pour {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("date", "Date"),
            req("heure", "Heure"),
            req("lieu", "Lieu"),
            opt("numero", "Numéro de la commission"),
            opt("motif", "Situation examinée"),
            opt("membres", "Membres de la commission"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Vous êtes invités, avec {eleve}, élève de {classe}, à la commission éducative de l'établissement.

= Date : {date}
= Heure : {heure}
= Lieu : {lieu}
= Référence : {numero}
= Membres : {membres}
= Situation examinée : {motif}

La commission éducative cherche, avec vous et votre enfant, une réponse éducative adaptée : engagement, mesure de responsabilisation, tutorat, fiche de suivi, orientation vers un professionnel. Elle ne prononce aucune sanction.

Si vous ne pouvez pas venir, prévenez la vie scolaire pour convenir d'un autre moment.

--- Réponse à retourner à la vie scolaire
Commission éducative du {date} à {heure} — {eleve}
[ ] Nous serons présents   [ ] Nous demandons un autre horaire :
Signature :",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{date}", "{heure}", "{lieu}"],
        references: &["R511-19-1"],
        a_relire: None,
    },
    Modele {
        code: "convocation_entretien_famille",
        titre: "Convocation de la famille à un entretien",
        domaine: Domaine::Discipline,
        forme: Forme::Convocation,
        objet: "Entretien au sujet de {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("date", "Date"),
            req("heure", "Heure"),
            req("lieu", "Lieu"),
            req("interlocuteur", "Personne qui reçoit"),
            opt("motif", "Objet de l'entretien"),
            opt("presence_eleve", "Présence de l'élève demandée"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Nous souhaitons vous rencontrer au sujet de la scolarité de {eleve}, élève de {classe}.

= Date : {date}
= Heure : {heure}
= Lieu : {lieu}
= Vous serez reçus par : {interlocuteur}
= Objet : {motif}

?presence_eleve La présence de votre enfant est souhaitée.

Si cet horaire ne vous convient pas, proposez-nous en un autre par la messagerie de l'ENT ou auprès du secrétariat.",
        signatures: &["Pour l'établissement"],
        mentions_obligatoires: &["{date}", "{heure}", "{lieu}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "avis_punition",
        titre: "Avis de punition",
        domaine: Domaine::Discipline,
        forme: Forme::Lettre,
        objet: "Punition donnée à {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("punition", "Punition"),
            req("motif", "Motif"),
            opt("faits_le", "Date des faits"),
            opt("par", "Donnée par"),
            opt("date", "Date de la retenue"),
            opt("heure", "Horaire"),
            opt("lieu", "Salle"),
            opt("travail", "Travail à faire"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Nous vous informons qu'une punition scolaire a été donnée à {eleve}, élève de {classe}.

= Punition : {punition}
= Faits du : {faits_le}
= Motif : {motif}
= Donnée par : {par}
= Retenue le : {date}
= Horaire : {heure}
= Salle : {lieu}
= Travail à faire : {travail}

?date La présence à la retenue est obligatoire. En cas d'empêchement sérieux, prévenez la vie scolaire avant la date prévue.

Une punition scolaire n'est pas inscrite au dossier administratif de l'élève.

--- Coupon à retourner signé
Punition de {eleve} ({classe})
Date et signature d'un responsable :",
        signatures: &["Vie scolaire"],
        mentions_obligatoires: &["{motif}"],
        references: &["R511-13"],
        a_relire: None,
    },
    Modele {
        code: "compte_rendu_commission_educative",
        titre: "Compte rendu de la commission éducative",
        domaine: Domaine::Discipline,
        forme: Forme::Releve,
        objet: "",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("date", "Date"),
            req("presents", "Présents"),
            req("situation", "Situation examinée"),
            req("decisions", "Mesures retenues"),
            opt("absents", "Absents ou excusés"),
            opt("parole_eleve", "Ce qu'exprime l'élève"),
            opt("parole_famille", "Ce qu'exprime la famille"),
            opt("bilan", "Date du bilan"),
            opt("numero", "Référence"),
        ],
        tables: &[],
        corps: "= Référence : {numero}
= Élève : {eleve}
= Classe : {classe}
= Séance du : {date}
= Présents : {presents}
= Absents ou excusés : {absents}
= Bilan prévu le : {bilan}

## Situation examinée

{situation}

?parole_eleve ## Ce qu'exprime l'élève
?parole_eleve {parole_eleve}

?parole_famille ## Ce qu'exprime la famille
?parole_famille {parole_famille}

## Mesures retenues

{decisions}

La commission éducative ne prononce aucune sanction.",
        signatures: &["Le président de la commission", "La famille"],
        mentions_obligatoires: &["{decisions}"],
        references: &["R511-19-1"],
        a_relire: None,
    },
    Modele {
        code: "contrat_suivi_educatif",
        titre: "Fiche de suivi éducatif",
        domaine: Domaine::Discipline,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("objectifs", "Objectifs"),
            req("debut", "Début"),
            req("bilan", "Date du bilan"),
            opt("referent", "Adulte référent"),
            opt("aides", "Aide apportée"),
            opt("numero", "Référence"),
        ],
        tables: &[tab("suivi", &["Jour", "Matin", "Après-midi", "Observation"])],
        corps: "= Référence : {numero}
= Élève : {eleve}
= Classe : {classe}
= Adulte référent : {referent}
= Du : {debut}
= Bilan prévu le : {bilan}

## Objectifs

{objectifs}

?aides ## Aide apportée
?aides {aides}

## Suivi quotidien

@table suivi

Cet engagement est un outil éducatif : il n'est pas une sanction et n'entre pas au dossier disciplinaire.",
        signatures: &["L'élève", "La famille", "L'adulte référent"],
        mentions_obligatoires: &["{objectifs}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "lettre_non_reinscription",
        titre: "Non-réinscription",
        domaine: Domaine::Discipline,
        forme: Forme::Lettre,
        objet: "Non-réinscription de {eleve} à la rentrée {annee}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("annee", "Année scolaire concernée"),
            req("motifs", "Motifs"),
            opt("entretiens", "Entretiens et avertissements préalables"),
            opt("recours", "Recours prévu par le contrat ou le règlement"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Après examen de la situation de {eleve}, élève de {classe}, nous vous informons que nous ne proposerons pas de renouveler son contrat de scolarisation pour l'année {annee}.

?entretiens Cette décision fait suite à : {entretiens}.

## Motifs

{motifs}

{eleve} reste élève de l'établissement, avec les mêmes droits, jusqu'à la fin de l'année scolaire en cours. Nous restons à votre disposition pour préparer son inscription dans un autre établissement et transmettre son dossier.

?recours {recours}",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{motifs}"],
        references: &[],
        a_relire: Some("Établissement privé : le contrat de scolarisation fixe le délai de prévenance et la forme (souvent un recommandé avant une date butoir) ; la non-réinscription ne doit pas masquer une exclusion prononcée sans procédure. Ne s'applique pas à un établissement public."),
    },
    Modele {
        code: "convention_responsabilisation",
        titre: "Convention de mesure de responsabilisation",
        domaine: Domaine::Discipline,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("etablissement", "Établissement"),
            req("structure", "Structure d'accueil"),
            req("responsable_structure", "Représentant de la structure"),
            req("eleve", "Élève"),
            req("classe", "Classe"),
            req("activites", "Activités confiées"),
            req("heures", "Nombre d'heures (vingt au plus)"),
            req("horaires", "Dates et horaires, hors temps de classe"),
            req("tuteur", "Personne qui encadre"),
            req("objectif", "Objectif éducatif"),
            opt("assurance", "Assurance"),
        ],
        tables: &[],
        corps: "Entre l'établissement {etablissement}, représenté par son chef d'établissement, et {structure}, représentée par {responsable_structure}.

= Élève : {eleve}
= Classe : {classe}
= Personne qui encadre : {tuteur}
= Durée : {heures} heure(s)
= Dates et horaires : {horaires}
= Assurance : {assurance}

## Objectif éducatif

{objectif}

## Activités

{activites}

La mesure de responsabilisation se déroule en dehors des heures d'enseignement et n'excède pas vingt heures. Les activités respectent la dignité de l'élève, sa santé et sa sécurité, et restent adaptées à son âge et à ses capacités. L'élève demeure sous la responsabilité de son établissement. La structure prévient l'établissement de toute absence ou difficulté.

Si la mesure est exécutée hors de l'établissement, l'accord de l'élève, et celui de ses représentants légaux s'il est mineur, est recueilli.",
        signatures: &["Chef d'établissement", "La structure d'accueil", "L'élève", "Le représentant légal"],
        mentions_obligatoires: &["vingt heures"],
        references: &["R511-13 II"],
        a_relire: Some("Convention à comparer au modèle arrêté par le conseil d'administration ou au règlement intérieur (privé)."),
    },
];
