//! Personnel. Références : code du travail D1234-6 (certificat de travail), L1234-20 (reçu pour
//! solde de tout compte), L1221-19 et L1242-12 (période d'essai, mentions du CDD) ; code de la
//! sécurité sociale L911-8 (maintien de la santé et de la prévoyance).

use super::{opt, req, tab};
use crate::{Domaine, Forme, Modele};

const RELIRE_CONTRAT: Option<&str> = Some(
    "Contrat à faire relire : convention collective applicable, classification, période d'essai (L1221-19), motif et mentions obligatoires d'un contrat à durée déterminée (L1242-12), temps partiel (L3123-6), maîtres sous contrat (agents publics, hors de ce modèle).",
);

pub(super) const MODELES: &[Modele] = &[
    Modele {
        code: "attestation_emploi",
        titre: "Attestation d'emploi",
        domaine: Domaine::Personnel,
        forme: Forme::Attestation,
        objet: "",
        champs: &[
            req("signataire", "Signataire"),
            req("fonction", "Fonction du signataire"),
            req("employeur", "Employeur"),
            req("agent", "Personne concernée"),
            req("emploi", "Emploi occupé"),
            req("depuis", "Date d'entrée"),
            opt("contrat", "Type de contrat"),
            opt("quotite", "Temps de travail"),
            opt("jusqu_au", "Fin prévue"),
        ],
        tables: &[],
        corps: "Je, {signataire}, {fonction}, atteste que {agent} est employé(e) par {employeur} depuis le {depuis} en qualité de {emploi}.

= Type de contrat : {contrat}
= Temps de travail : {quotite}
= Fin prévue : {jusqu_au}

Attestation établie à la demande de l'intéressé(e) pour servir et valoir ce que de droit. Aucune information sur la rémunération n'y figure.",
        signatures: &["L'employeur"],
        mentions_obligatoires: &["{agent}", "{depuis}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "ordre_mission",
        titre: "Ordre de mission",
        domaine: Domaine::Personnel,
        forme: Forme::Lettre,
        objet: "Mission : {objet_mission}",
        champs: &[
            req("agent", "Personne en mission"),
            req("emploi", "Emploi"),
            req("objet_mission", "Objet"),
            req("destination", "Lieu"),
            req("debut", "Départ"),
            req("fin", "Retour"),
            opt("transport", "Moyen de transport"),
            opt("frais", "Prise en charge des frais"),
            opt("remplacement", "Remplacement prévu"),
        ],
        tables: &[],
        corps: "{agent}, {emploi}, est chargé de la mission suivante.

= Objet : {objet_mission}
= Lieu : {destination}
= Départ : {debut}
= Retour : {fin}
= Transport : {transport}
= Frais : {frais}
= Remplacement : {remplacement}

Les frais sont remboursés sur justificatifs, selon les règles de l'établissement.",
        signatures: &["Chef d'établissement", "La personne en mission"],
        mentions_obligatoires: &["{debut}", "{fin}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "lettre_mission",
        titre: "Lettre de mission",
        domaine: Domaine::Personnel,
        forme: Forme::Lettre,
        objet: "Mission de {mission}",
        champs: &[
            req("agent", "Personne désignée"),
            req("mission", "Mission"),
            req("annee", "Année scolaire"),
            req("taches", "Ce qui est attendu"),
            opt("classe", "Classe ou niveau"),
            opt("decharge", "Temps ou indemnité attribués"),
            opt("bilan", "Bilan attendu"),
        ],
        tables: &[],
        corps: "Madame, Monsieur,

Je vous confie, {agent}, la mission de {mission} pour l'année scolaire {annee}.

= Classe ou niveau : {classe}
= Temps ou indemnité : {decharge}
= Bilan attendu : {bilan}

## Ce qui est attendu

{taches}

Je vous remercie de votre engagement.",
        signatures: &["Chef d'établissement"],
        mentions_obligatoires: &["{taches}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "convocation_reunion",
        titre: "Convocation à une réunion",
        domaine: Domaine::Personnel,
        forme: Forme::Convocation,
        objet: "{reunion}",
        champs: &[
            req("reunion", "Réunion"),
            req("date", "Date"),
            req("heure", "Heure"),
            req("lieu", "Lieu"),
            req("ordre_du_jour", "Ordre du jour"),
            opt("duree", "Durée prévue"),
            opt("obligatoire", "Présence obligatoire"),
        ],
        tables: &[],
        corps: "Vous êtes invité à la réunion suivante.

= Réunion : {reunion}
= Date : {date}
= Heure : {heure}
= Lieu : {lieu}
= Durée prévue : {duree}

## Ordre du jour

{ordre_du_jour}

?obligatoire Votre présence est obligatoire. Signalez à l'avance tout empêchement.",
        signatures: &["La direction"],
        mentions_obligatoires: &["{date}", "{heure}", "{lieu}"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "contrat_travail",
        titre: "Contrat de travail",
        domaine: Domaine::Personnel,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("employeur", "Employeur"),
            req("adresse_employeur", "Adresse de l'employeur"),
            req("representant", "Représenté par"),
            req("agent", "Salarié"),
            req("naissance", "Date de naissance"),
            req("adresse_agent", "Adresse du salarié"),
            req("emploi", "Emploi et classification"),
            req("debut", "Date d'embauche"),
            req("lieu", "Lieu de travail"),
            req("quotite", "Durée du travail"),
            req("remuneration", "Rémunération"),
            req("convention", "Convention collective"),
            opt("cdi", "Durée indéterminée"),
            opt("cdd", "Durée déterminée"),
            opt("motif_cdd", "Motif du recours au contrat à durée déterminée"),
            opt("remplace", "Salarié remplacé et sa qualification"),
            opt("fin", "Terme ou durée minimale"),
            opt("essai", "Période d'essai"),
            opt("caisse", "Caisse de retraite complémentaire et prévoyance"),
            opt("repartition", "Répartition des horaires (temps partiel)"),
        ],
        tables: &[],
        corps: "Entre {employeur}, {adresse_employeur}, représenté par {representant}, et {agent}, né(e) le {naissance}, demeurant {adresse_agent}.

## Article 1 — Engagement

?cdi {agent} est engagé(e) à durée indéterminée à compter du {debut}.

?cdd {agent} est engagé(e) à durée déterminée à compter du {debut}. Motif : {motif_cdd}.

?cdd Terme ou durée minimale : {fin}.

?remplace Salarié remplacé : {remplace}.

## Article 2 — Emploi et lieu de travail

Emploi et classification : {emploi}. Lieu de travail : {lieu}.

## Article 3 — Période d'essai

?essai La période d'essai est de {essai}.
?!essai Le présent contrat ne prévoit pas de période d'essai.

## Article 4 — Durée du travail

{quotite}

?repartition Répartition des horaires : {repartition}. Les modalités de modification de cette répartition et les limites des heures complémentaires sont celles de la convention collective et de la loi.

## Article 5 — Rémunération

{remuneration}

## Article 6 — Congés, préavis et textes applicables

Les congés payés et le préavis sont ceux prévus par la loi et par la convention collective : {convention}.

?caisse Retraite complémentaire et prévoyance : {caisse}.

## Article 7 — Obligations

Le salarié respecte le règlement intérieur, le caractère propre de l'établissement le cas échéant, et la confidentialité des informations relatives aux élèves, aux familles et au personnel.",
        signatures: &["L'employeur", "Le salarié (précédé de « lu et approuvé »)"],
        mentions_obligatoires: &["{emploi}", "{debut}", "{remuneration}"],
        references: &["L1221-19", "L1242-12", "L3123-6"],
        a_relire: RELIRE_CONTRAT,
    },
    Modele {
        code: "avenant_contrat",
        titre: "Avenant au contrat de travail",
        domaine: Domaine::Personnel,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("employeur", "Employeur"),
            req("agent", "Salarié"),
            req("contrat_du", "Date du contrat"),
            req("modifications", "Modifications"),
            req("effet", "Date d'effet"),
        ],
        tables: &[],
        corps: "Entre {employeur} et {agent}, il est convenu de modifier le contrat de travail du {contrat_du}.

## Modifications

{modifications}

Ces modifications prennent effet le {effet}. Les autres clauses du contrat restent inchangées.",
        signatures: &["L'employeur", "Le salarié (précédé de « lu et approuvé »)"],
        mentions_obligatoires: &["{modifications}", "{effet}"],
        references: &["L1222-6"],
        a_relire: RELIRE_CONTRAT,
    },
    Modele {
        code: "certificat_travail",
        titre: "Certificat de travail",
        domaine: Domaine::Personnel,
        forme: Forme::Attestation,
        objet: "",
        champs: &[
            req("employeur", "Employeur"),
            req("signataire", "Signataire"),
            req("agent", "Salarié"),
            req("entree", "Date d'entrée"),
            req("sortie", "Date de sortie"),
            opt("portabilite", "Maintien de la santé et de la prévoyance"),
            opt("organismes", "Organismes assureurs"),
        ],
        tables: &[tab("emplois", &["Emploi occupé", "Du", "Au"])],
        corps: "Je soussigné(e) {signataire}, agissant pour {employeur}, certifie avoir employé {agent} du {entree} au {sortie}.

@table emplois

?portabilite {agent} bénéficie du maintien des garanties de santé et de prévoyance prévu à l'article L911-8 du code de la sécurité sociale, sous réserve de remplir ses conditions, notamment l'indemnisation par l'assurance chômage.
?organismes Organismes assureurs : {organismes}.",
        signatures: &["L'employeur"],
        mentions_obligatoires: &["{entree}", "{sortie}", "@table emplois"],
        references: &["D1234-6", "L911-8"],
        a_relire: Some("Le certificat ne contient que les mentions de D1234-6 et l'information sur le maintien des garanties (L911-8) : ne rien ajouter qui juge le salarié."),
    },
    Modele {
        code: "recu_solde_tout_compte",
        titre: "Reçu pour solde de tout compte",
        domaine: Domaine::Personnel,
        forme: Forme::Releve,
        objet: "",
        champs: &[
            req("employeur", "Employeur"),
            req("agent", "Salarié"),
            req("fin", "Date de fin du contrat"),
            req("total", "Total versé"),
            opt("mode", "Mode de paiement"),
        ],
        tables: &[tab("sommes", &["Nature de la somme", "Montant brut", "Montant net"])],
        corps: "Je soussigné(e) {agent} reconnais avoir reçu de {employeur}, pour solde de tout compte à la fin de mon contrat le {fin}, la somme de {total}, détaillée ci-dessous.

= Mode de paiement : {mode}

@table sommes

Le présent reçu pour solde de tout compte est établi en double exemplaire, dont un m'est remis. Il peut être dénoncé par lettre recommandée dans les six mois qui suivent sa signature ; au-delà, il libère l'employeur pour les sommes qui y sont mentionnées.

= Fait le : 
= À : ",
        signatures: &["Le salarié", "L'employeur"],
        mentions_obligatoires: &["solde de tout compte", "six mois", "double exemplaire", "@table sommes"],
        references: &["L1234-20", "D1234-7"],
        a_relire: Some("Détail des sommes exigé (pas de somme globale) ; date de signature apposée par le salarié."),
    },
];
