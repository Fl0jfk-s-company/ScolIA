//! Scolarité, courrier libre et pièces remises aux familles sur les frais.
//! Références : code de l'éducation R131-3 (radiation et certificat à produire à l'école suivante),
//! L442-5 (enseignement privé sous contrat) ; code de la consommation L212-1 (clauses abusives).

use super::{opt, req, tab};
use crate::{Domaine, Forme, Modele};

const RELIRE_CONTRAT: Option<&str> = Some(
    "Le contrat de scolarisation engage l'établissement et la famille : conditions de résiliation, acompte, frais restant dus en cas de départ, clauses abusives (code de la consommation) et protection des données sont à faire relire avant la première signature, avec le contrat diocésain ou de l'organisme de gestion s'il existe.",
);

pub(super) const MODELES: &[Modele] = &[
    Modele {
        code: "certificat_radiation",
        titre: "Certificat de radiation",
        domaine: Domaine::Scolarite,
        forme: Forme::Attestation,
        objet: "",
        champs: &[
            req("chef", "Chef d'établissement"),
            req("etablissement", "Établissement"),
            req("eleve", "Élève"),
            req("date_radiation", "Date de radiation"),
            opt("naissance", "Date de naissance"),
            opt("ine", "Identifiant national (INE)"),
            opt("classe", "Dernière classe suivie"),
            opt("annee", "Année scolaire"),
            opt("entree", "Date d'entrée dans l'établissement"),
            opt("nouvel_etablissement", "Établissement de destination"),
            opt("motif", "Motif"),
        ],
        tables: &[],
        corps: "Je soussigné(e) {chef}, chef de l'établissement {etablissement}, certifie que l'élève désigné ci-dessous est radié des effectifs de l'établissement à compter du {date_radiation}.

= Élève : {eleve}
= Né(e) le : {naissance}
= INE : {ine}
= Dernière classe : {classe}
= Année scolaire : {annee}
= Date d'entrée : {entree}
= Établissement de destination : {nouvel_etablissement}
= Motif : {motif}

Ce certificat est à remettre au chef de l'établissement qui accueille l'élève.",
        signatures: &["Le chef d'établissement"],
        mentions_obligatoires: &["radié"],
        references: &["Code de l'éducation, R131-3"],
        a_relire: None,
    },
    Modele {
        code: "contrat_scolarisation",
        titre: "Contrat de scolarisation",
        domaine: Domaine::Scolarite,
        forme: Forme::Contrat,
        objet: "",
        champs: &[
            req("etablissement", "Établissement"),
            req("chef", "Chef d'établissement"),
            req("responsables", "Représentants légaux (nom et adresse)"),
            req("eleve", "Élève"),
            req("classe", "Classe ou niveau"),
            req("annee", "Année scolaire"),
            opt("naissance", "Date de naissance"),
            opt("regime", "Régime (externe, demi-pensionnaire, interne)"),
            opt("contribution", "Contribution des familles pour l'année"),
            opt("modalites", "Modalités de paiement"),
            opt("acompte", "Acompte versé à l'inscription"),
            opt("options", "Options et services choisis"),
            opt("preavis", "Préavis de résiliation"),
        ],
        tables: &[],
        corps: "Entre l'établissement {etablissement}, représenté par {chef}, et les représentants légaux de l'élève : {responsables}.

= Élève : {eleve}
= Né(e) le : {naissance}
= Classe ou niveau : {classe}
= Année scolaire : {annee}
= Régime : {regime}
= Options et services : {options}

## Article 1 — Objet

L'établissement scolarise l'élève pour l'année scolaire {annee}, en classe de {classe}, dans le respect des programmes et du contrat qui le lie à l'État. La famille déclare avoir pris connaissance du projet éducatif et du règlement intérieur et s'engage à les respecter.

## Article 2 — Engagements de l'établissement

L'établissement assure les enseignements prévus, tient la famille informée de la scolarité et de l'assiduité de l'élève et l'accueille dans les conditions de sécurité qui s'imposent à lui.

## Article 3 — Engagements de la famille

La famille veille à l'assiduité de l'élève, signale tout changement de situation et règle les frais de scolarité et les services choisis.

## Article 4 — Frais de scolarité

?contribution Contribution des familles pour l'année : {contribution}.
?!contribution La contribution des familles et les services facturés sont ceux des tarifs remis à la famille pour l'année.

?acompte Acompte versé à l'inscription : {acompte}, déduit de la contribution.

?modalites Modalités de paiement : {modalites}.

## Article 5 — Durée et résiliation

Le contrat vaut pour l'année scolaire. Chaque partie peut y mettre fin pour un motif sérieux, notifié par écrit.

?preavis Préavis : {preavis}.

Les frais sont dus au prorata de la période commencée, sauf départ pour un motif sérieux et légitime.

## Article 6 — Données personnelles

Les données recueillies servent à la gestion de la scolarité. La famille dispose des droits d'accès, de rectification et d'opposition prévus par le règlement général sur la protection des données, à exercer auprès de l'établissement.

Fait en deux exemplaires, dont un remis à la famille.",
        signatures: &[
            "Le chef d'établissement",
            "Les représentants légaux (précédé de « Lu et approuvé »)",
            "L'élève",
        ],
        mentions_obligatoires: &["règlement intérieur", "protection des données"],
        references: &["Code de l'éducation, L442-5", "Code de la consommation, L212-1"],
        a_relire: RELIRE_CONTRAT,
    },
    Modele {
        code: "lettre_libre",
        titre: "Lettre à en-tête",
        domaine: Domaine::Scolarite,
        forme: Forme::Lettre,
        objet: "{objet}",
        champs: &[
            req("objet", "Objet"),
            req("texte", "Texte de la lettre"),
            req("signataire", "Signataire"),
            opt("appel", "Formule d'appel (Madame, Monsieur…)"),
            opt("fonction", "Fonction du signataire"),
            opt("eleve", "Élève concerné"),
            opt("classe", "Classe"),
        ],
        tables: &[],
        corps: "= Concerne : {eleve}
= Classe : {classe}

?appel {appel},
?!appel Madame, Monsieur,

{texte}

Je vous prie d'agréer l'expression de mes salutations distinguées.

{signataire}

?fonction {fonction}",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "echeancier_paiement",
        titre: "Échéancier de paiement",
        domaine: Domaine::Finances,
        forme: Forme::Releve,
        objet: "",
        champs: &[
            req("eleve", "Élève"),
            req("annee", "Année scolaire"),
            opt("classe", "Classe"),
            opt("responsable", "Payeur"),
            opt("total_du", "Total des échéances"),
        ],
        tables: &[tab("echeances", &["Date", "Libellé", "Facture", "Montant"])],
        corps: "= Élève : {eleve}
= Classe : {classe}
= Année scolaire : {annee}
= Payeur : {responsable}

@table echeances

?total_du > Total des échéances : {total_du}.

Les montants sont ceux des factures établies à ce jour ; une facture peut couvrir d'autres enfants ou prestations que la scolarité de cet élève.",
        signatures: &[],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "attestation_frais_payes",
        titre: "Attestation de frais de scolarité payés",
        domaine: Domaine::Finances,
        forme: Forme::Attestation,
        objet: "",
        champs: &[
            req("chef", "Signataire"),
            req("etablissement", "Établissement"),
            req("eleve", "Élève"),
            req("annee_civile", "Année civile"),
            req("total_regle", "Total réglé"),
            opt("classe", "Classe"),
            opt("responsable", "Payeur"),
        ],
        tables: &[tab("reglements", &["Date", "Moyen", "Facture", "Montant"])],
        corps: "Je soussigné(e) {chef}, pour l'établissement {etablissement}, atteste avoir reçu au cours de l'année civile {annee_civile} la somme de {total_regle} au titre des factures concernant l'élève {eleve}.

= Classe : {classe}
= Payeur : {responsable}

@table reglements

Ces règlements portent sur les factures citées, qui peuvent couvrir d'autres enfants ou prestations. Cette attestation est délivrée pour servir et valoir ce que de droit.",
        signatures: &["Pour l'établissement"],
        mentions_obligatoires: &[],
        references: &[],
        a_relire: None,
    },
];
