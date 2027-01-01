//! Inscription et réinscription : accusé de réception, pièces manquantes, entretien, réinscription.
//! Le règlement financier complète le contrat de scolarisation (code de la consommation, L212-1).

use super::{opt, req, tab};
use crate::{Domaine, Forme, Modele};

pub(super) const MODELES: &[Modele] = &[
    Modele {
        code: "accuse_reception_dossier",
        titre: "Accusé de réception d'un dossier",
        domaine: Domaine::Inscription,
        forme: Forme::Lettre,
        objet: "Réception du dossier de {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe demandée"),
            req("annee", "Année scolaire demandée"),
            req("recu_le", "Date de réception"),
            opt("suite", "Suite et délai annoncés"),
            opt("signataire", "Signataire"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Nous avons bien reçu le {recu_le} le dossier de {eleve}, en vue d'une entrée en {classe} pour l'année scolaire {annee}.

?suite {suite}
?!suite Le dossier va être étudié. La réception du dossier ne vaut pas admission.

Nous vous prions d'agréer l'expression de nos salutations distinguées.

?signataire {signataire}",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "demande_pieces",
        titre: "Demande de pièces manquantes",
        domaine: Domaine::Inscription,
        forme: Forme::Lettre,
        objet: "Pièces manquantes au dossier de {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("date_limite", "Date limite de remise"),
            opt("classe", "Classe"),
            opt("signataire", "Signataire"),
        ],
        tables: &[tab("pieces", &["Pièce", "Remarque"])],
        corps: "= Élève : {eleve}
= Classe : {classe}

Madame, Monsieur,

Le dossier n'est pas complet. Merci de nous remettre les pièces suivantes avant le {date_limite} :

@table pieces

Sans ces pièces, le dossier ne peut pas être traité.

Nous vous prions d'agréer l'expression de nos salutations distinguées.

?signataire {signataire}",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "convocation_entretien_admission",
        titre: "Entretien d'admission",
        domaine: Domaine::Inscription,
        forme: Forme::Convocation,
        objet: "Entretien d'admission de {eleve}",
        champs: &[
            req("eleve", "Candidat"),
            req("date", "Date"),
            req("heure", "Heure"),
            req("lieu", "Lieu"),
            opt("classe", "Classe demandée"),
            opt("avec", "Personne qui reçoit"),
            opt("test", "Test ou épreuve prévus"),
            opt("documents", "Documents à apporter"),
            opt("contact", "Contact en cas d'empêchement"),
            opt("signataire", "Signataire"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Nous avons le plaisir de vous proposer un entretien en vue de l'admission de {eleve}. La présence du candidat est attendue.

= Date : {date}
= Heure : {heure}
= Lieu : {lieu}
= Classe demandée : {classe}
= Vous serez reçus par : {avec}
= Test prévu : {test}
= À apporter : {documents}

En cas d'empêchement, merci de nous prévenir pour convenir d'une autre date.

?contact Contact : {contact}.

Cet entretien ne préjuge pas de la décision d'admission.

?signataire {signataire}

--- Coupon-réponse
Candidat : {eleve}. Entretien du {date} à {heure}.
[ ] Nous serons présents.   [ ] Nous ne pourrons pas venir.
Signature :",
        signatures: &[],
        mentions_obligatoires: &["décision d'admission"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "decision_admission",
        titre: "Décision sur une candidature",
        domaine: Domaine::Inscription,
        forme: Forme::Lettre,
        objet: "Candidature de {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe demandée"),
            req("annee", "Année scolaire demandée"),
            req("decision", "Décision"),
            opt("motif", "Motif"),
            opt("suite", "Démarches à accomplir"),
            opt("signataire", "Signataire"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Après étude du dossier de {eleve} pour une entrée en {classe} à la rentrée {annee}, voici notre décision : {decision}.

?motif Motif : {motif}.

?suite {suite}

Nous vous prions d'agréer l'expression de nos salutations distinguées.

?signataire {signataire}",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "proposition_de_place",
        titre: "Proposition de place",
        domaine: Domaine::Inscription,
        forme: Forme::Lettre,
        objet: "Une place pour {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("classe", "Classe proposée"),
            req("annee", "Année scolaire"),
            req("date_limite", "Date limite de réponse"),
            opt("conditions", "Conditions de confirmation"),
            opt("signataire", "Signataire"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Une place est disponible pour {eleve} en {classe} à la rentrée {annee}.

> Merci de nous répondre avant le {date_limite}. Sans réponse à cette date, la place sera proposée à une autre famille.

?conditions {conditions}

Nous vous prions d'agréer l'expression de nos salutations distinguées.

?signataire {signataire}",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "reponse_recours",
        titre: "Réponse à un recours",
        domaine: Domaine::Inscription,
        forme: Forme::Lettre,
        objet: "Votre recours pour {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("recu_le", "Date de réception du recours"),
            req("reponse", "Réponse apportée"),
            opt("motif", "Motifs"),
            opt("voies", "Autres voies possibles"),
            opt("signataire", "Signataire"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Nous avons réexaminé la situation de {eleve} à la suite de votre recours reçu le {recu_le}. Notre réponse : {reponse}.

?motif {motif}

?voies {voies}

Nous vous prions d'agréer l'expression de nos salutations distinguées.

?signataire {signataire}",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "lettre_reinscription",
        titre: "Réinscription",
        domaine: Domaine::Inscription,
        forme: Forme::Lettre,
        objet: "Réinscription de {eleve} pour l'année {annee_suivante}",
        champs: &[
            req("eleve", "Élève"),
            req("annee_suivante", "Année scolaire préparée"),
            req("date_limite", "Date limite de réponse"),
            opt("classe", "Classe actuelle"),
            opt("modalites", "Comment répondre"),
            opt("tarifs", "Tarifs ou document joint"),
            opt("acompte", "Acompte demandé"),
            opt("pieces", "Pièces à joindre"),
            opt("signataire", "Signataire"),
        ],
        tables: &[],
        corps: "= Élève : {eleve}
= Classe actuelle : {classe}

Madame, Monsieur,

Nous préparons l'année scolaire {annee_suivante}. Merci de nous dire avant le {date_limite} si vous souhaitez réinscrire {eleve}.

?modalites {modalites}

?tarifs Tarifs : {tarifs}.

?acompte Acompte à verser avec la réponse : {acompte}.

?pieces Pièces à joindre : {pieces}.

?signataire {signataire}

--- Réponse à retourner avant le {date_limite}
Élève : {eleve}.
[ ] Nous réinscrivons notre enfant.   [ ] Nous ne le réinscrivons pas.
Date et signatures des représentants légaux :",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "confirmation_non_reinscription",
        titre: "Confirmation de non-réinscription",
        domaine: Domaine::Inscription,
        forme: Forme::Lettre,
        objet: "Départ de {eleve}",
        champs: &[
            req("eleve", "Élève"),
            req("annee_suivante", "Année scolaire concernée"),
            opt("classe", "Classe actuelle"),
            opt("demande_le", "Date de la demande de la famille"),
            opt("signataire", "Signataire"),
        ],
        tables: &[],
        corps: "= Élève : {eleve}
= Classe actuelle : {classe}

Madame, Monsieur,

Nous prenons acte de votre décision de ne pas réinscrire {eleve} pour l'année scolaire {annee_suivante}.

?demande_le Votre demande est datée du {demande_le}.

Le certificat de radiation vous sera remis à la fin de la scolarité dans notre établissement. Les sommes restant dues le demeurent selon le contrat de scolarisation.

Nous souhaitons à {eleve} une bonne continuation.

?signataire {signataire}",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "reglement_financier",
        titre: "Règlement financier",
        domaine: Domaine::Inscription,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("etablissement", "Établissement"),
            req("annee", "Année scolaire"),
            req("contribution", "Contribution des familles"),
            req("echeances", "Calendrier des paiements"),
            opt("moyens", "Moyens de paiement acceptés"),
            opt("services", "Services facturés en plus"),
            opt("reductions", "Réductions"),
            opt("impayes", "Conduite en cas d'impayé"),
            opt("regle_depart", "Règle en cas de départ en cours d'année"),
            opt("eleve", "Élève"),
        ],
        tables: &[],
        corps: "Règlement financier de l'établissement {etablissement}, année scolaire {annee}. Il complète le contrat de scolarisation.

?eleve Élève : {eleve}.

## Article 1 — Contribution des familles

{contribution}

## Article 2 — Services facturés

?services {services}
?!services Les services choisis (restauration, études, garderie, internat) sont facturés aux tarifs remis aux familles.

## Article 3 — Paiement

Calendrier : {echeances}.

?moyens Moyens de paiement acceptés : {moyens}.

## Article 4 — Réductions

?reductions {reductions}
?!reductions Aucune réduction n'est prévue en dehors de celles que l'établissement accorde par écrit.

## Article 5 — Impayés

?impayes {impayes}
?!impayes En cas de retard, l'établissement prend contact avec la famille pour convenir d'une solution avant toute autre démarche.

## Article 6 — Départ en cours d'année

?regle_depart {regle_depart}
?!regle_depart Les frais sont dus pour la période commencée, sauf départ pour un motif sérieux et légitime.",
        signatures: &["Le chef d'établissement", "Les représentants légaux (précédé de « Lu et approuvé »)"],
        mentions_obligatoires: &["contrat de scolarisation"],
        references: &["Code de la consommation, L212-1"],
        a_relire: Some("Règlement financier annexé au contrat : frais dus en cas de départ, pénalités d'impayé et clauses abusives à faire relire avant la première signature."),
    },
];
