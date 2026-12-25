//! Listes et impressions courantes. Aucune donnée de santé ni motif d'absence n'y figure.

use super::{opt, req, tab};
use crate::{Domaine, Forme, Modele};

pub(super) const MODELES: &[Modele] = &[
    Modele {
        code: "liste_classe",
        titre: "Liste de classe",
        domaine: Domaine::Listes,
        forme: Forme::Liste,
        objet: "",
        champs: &[
            req("classe", "Classe ou groupe"),
            req("annee", "Année scolaire"),
            opt("professeur_principal", "Professeur principal"),
            opt("effectif", "Effectif"),
        ],
        tables: &[tab("eleves", &["N°", "Nom", "Prénom", "", "", "", ""])],
        corps: "= Classe : {classe}
= Année scolaire : {annee}
= Professeur principal : {professeur_principal}
= Effectif : {effectif}

@table eleves",
        signatures: &[],
        mentions_obligatoires: &["@table eleves"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "appel_secours",
        titre: "Liste d'appel de secours",
        domaine: Domaine::Listes,
        forme: Forme::Liste,
        objet: "",
        champs: &[
            req("classe", "Classe ou groupe"),
            req("date", "Établie le"),
            opt("effectif", "Effectif"),
        ],
        tables: &[tab("eleves", &["Nom", "Prénom", "Présent", "Absent", "Remarque"])],
        corps: "> En cas d'évacuation ou de confinement : faire l'appel au point de rassemblement et signaler aussitôt tout élève manquant au responsable.

= Classe : {classe}
= Liste établie le : {date}
= Effectif : {effectif}
= Heure de l'appel : 
= Adulte responsable : 

@table eleves

= Élèves présents : 
= Élèves manquants : ",
        signatures: &[],
        mentions_obligatoires: &["@table eleves"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "emargement_reunion",
        titre: "Feuille d'émargement",
        domaine: Domaine::Listes,
        forme: Forme::Liste,
        objet: "",
        champs: &[
            req("reunion", "Réunion"),
            req("date", "Date"),
            opt("lieu", "Lieu"),
        ],
        tables: &[tab("participants", &["Nom", "Qualité", "Signature"])],
        corps: "= Réunion : {reunion}
= Date : {date}
= Lieu : {lieu}

@table participants",
        signatures: &[],
        mentions_obligatoires: &["@table participants"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "liste_participants",
        titre: "Liste des participants",
        domaine: Domaine::Listes,
        forme: Forme::Liste,
        objet: "",
        champs: &[
            req("intitule", "Sortie ou activité"),
            req("date", "Date"),
            opt("responsable", "Responsable"),
            opt("effectif", "Effectif"),
        ],
        tables: &[tab("participants", &["Nom", "Prénom", "Classe", "Aller", "Retour"])],
        corps: "= Sortie : {intitule}
= Date : {date}
= Responsable : {responsable}
= Effectif : {effectif}

@table participants",
        signatures: &["Le responsable"],
        mentions_obligatoires: &["@table participants"],
        references: &[],
        a_relire: None,
    },
    Modele {
        code: "etiquettes_adresses",
        titre: "Adresses des familles",
        domaine: Domaine::Listes,
        forme: Forme::Liste,
        objet: "",
        champs: &[req("selection", "Sélection")],
        tables: &[tab("adresses", &["Destinataire", "Adresse", "Code postal et ville"])],
        corps: "= Sélection : {selection}

@table adresses",
        signatures: &[],
        mentions_obligatoires: &["@table adresses"],
        references: &[],
        a_relire: None,
    },
];
