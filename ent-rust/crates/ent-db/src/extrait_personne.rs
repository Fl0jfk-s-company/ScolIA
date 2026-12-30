//! **Fournisseurs d'extrait** (socle 27, §6, R-RG14) : squelette du lot G0.
//!
//! Le droit d'accès (art. 15) assemble, pour une personne et une période, des **sections typées**
//! fournies par chaque socle. Ce fichier déclare le port et **qui couvre quelles tables** ; l'assemblage
//! lui-même est dans `droits_extrait.rs` (palier G3b : sujet **élève** par le moteur générique du registre,
//! sujet **personne** par cinq fournisseurs écrits ; tout autre cas rend une section « non couverte »). Rien
//! ici ne lit de donnée : le test ne vérifie que la couverture déclarée.
//!
//! Remplace l'ancien drapeau `export_portabilite` du registre (RG-D05), qui n'avait aucun lecteur.

use crate::registre_donnees::{ClasseTable, Portee};

/// Une section d'extrait renvoyée par un fournisseur (forme figée pour le lot G3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionExtrait {
    pub titre: String,
    pub lignes: Vec<String>,
    /// Références de pièces (documents du socle 7), jamais leur contenu.
    pub pieces: Vec<String>,
    pub destinataires_habituels: Vec<String>,
    pub sources: Vec<String>,
    /// Mentions de tiers à masquer avant remise (R-RG15) : rien ne part sans relecture.
    pub mentions_tiers: Vec<String>,
}

/// Un fournisseur déclaré : un code et les domaines du registre des tables qu'il couvre.
#[derive(Clone, Copy, Debug)]
pub struct Fournisseur {
    pub code: &'static str,
    pub socle: &'static str,
    pub domaines: &'static [&'static str],
    /// Écrit pour un sujet **personne** (parent pour lui-même, personnel) : fournisseurs du palier G3b (socles 1, 4, 6,
    /// 7 et 16). Pour un sujet **élève**, tous passent par le moteur générique du registre. Un fournisseur non écrit
    /// pour un sujet rend une section « non couverte » : jamais un silence (R-RG18).
    pub personne: bool,
}

const fn f(
    code: &'static str,
    socle: &'static str,
    domaines: &'static [&'static str],
) -> Fournisseur {
    Fournisseur {
        code,
        socle,
        domaines,
        personne: false,
    }
}

/// Fournisseur écrit pour un sujet personne.
const fn fp(
    code: &'static str,
    socle: &'static str,
    domaines: &'static [&'static str],
) -> Fournisseur {
    Fournisseur {
        code,
        socle,
        domaines,
        personne: true,
    }
}

/// Fournisseurs déclarés, par socle propriétaire.
pub const FOURNISSEURS: &[Fournisseur] = &[
    f("eleve", "2", &["dossier_eleve", "structure_scolaire"]),
    f("inscriptions", "3", &["inscriptions"]),
    fp("administratif", "4", &["dossier_personnes"]),
    fp("personnels", "6", &["personnels"]),
    f("assiduite", "12", &["assiduite"]),
    f("vie_scolaire", "13", &["vie_scolaire"]),
    f("cahier_de_textes", "14", &["cahier_textes"]),
    f("absences_personnels", "15", &["personnels_absences"]),
    fp("messagerie", "16", &["messagerie"]),
    f("evaluations", "21", &["evaluations_pedagogie"]),
    f("finances", "24", &["finances"]),
    f(
        "emploi_du_temps",
        "10",
        &["emploi_du_temps_structure", "portails"],
    ),
    f("communication", "8", &["communication_technique"]),
    f("demandes", "43", &["demandes"]),
    f("sorties_voyages", "42", &["sorties_voyages"]),
    f("stages", "39", &["stages"]),
    f("vie_pratique", "41", &["vie_pratique"]),
    // Socle 43 : activités périscolaires (inscriptions, présences, remises) et abonnements de transport de l'élève.
    f("periscolaire", "43", &["periscolaire", "transports"]),
    f("sante", "34", &["sante"]),
    // La plateforme (socles 28 et 66) : ouverture du compte, demandes d'aide de la personne.
    fp("comptes", "1", &["identite_acces", "plateforme"]),
    fp("documents", "7", &["documents"]),
    // Socle 32 (espaces de travail) : fichiers et métadonnées dont la personne est propriétaire ou déposante, ses appartenances
    // (membre ajouté) et les partages reçus ; sans le contenu des fichiers (pièces par référence) ; assemblage au lot G3.
    f("espaces", "32", &["espaces"]),
    f("conformite", "27", &["conformite"]),
];

/// Tables « données personnelles » qui n'entrent pas dans un extrait, avec la raison.
/// Règle générale : l'état technique éphémère (sessions, défis, codes) n'est pas une donnée de l'extrait.
pub fn hors_extrait(t: &ClasseTable) -> Option<&'static str> {
    if matches!(t.portee, Portee::Technique) {
        return Some("état technique éphémère (sessions, défis, codes à usage unique) : sans valeur pour la personne");
    }
    if t.domaine == "mise_en_service" {
        return Some("transit de mise en service : résumés minimisés de la file de rapprochement, purgés avec la zone de reprise ; la personne retrouve ses données dans son dossier, pas dans la trace de reprise");
    }
    if crate::conservation::socle_instances(t) {
        return Some("vie démocratique (socle 46) : mandats, élections, séances, projets d'élèves et accords aux associations, tenus avec leur procès-verbal ; la direction les remet sur demande, l'extrait automatique ne les couvre pas encore");
    }
    if t.nom == "ent_cg_declaration_interet" {
        return Some("déclarations d'intérêts des administrateurs et dirigeants (socle 48, CCG-75) : saisies par nom libre, sans lien à une fiche personne ; la direction les remet sur demande, l'extrait automatique ne peut pas les rattacher à coup sûr");
    }
    if t.nom == "ent_ech_export_personne" {
        return Some("trace des exports (identifiants seulement, aucune valeur) : la personne la lit par « mes transmissions »");
    }
    if t.nom == "ent_ech_disparu" {
        return Some("décision du secrétariat sur une fiche absente d'un fichier reçu (toujours scolarisé, sortie à enregistrer) : trace de travail, la direction la remet sur demande ; la sortie elle-même est dans la scolarité de l'extrait");
    }
    if t.domaine == "paie_rh" {
        return Some("dossier de paie et de personnel (NIR et IBAN scellés, pièces) : remis par un geste dédié, journalisé et à double validation (socle 49, lot RH12, D-041), jamais par l'extrait automatique");
    }
    // Tables nommées une à une : une nouvelle table comptable « données personnelles » doit faire l'objet de sa propre décision.
    if matches!(
        t.nom,
        "ent_cg_courriel_piece" | "ent_cg_courriel_recu" | "ent_cg_reception_expediteur"
    ) {
        return Some("factures reçues par courriel : adresse et message d'un fournisseur, sans lien avec un compte ou un dossier de l'établissement ; la comptabilité les remet sur demande, l'extrait automatique ne les couvre pas");
    }
    None
}

/// Fournisseurs qui couvrent une table.
pub fn fournisseurs_de(t: &ClasseTable) -> impl Iterator<Item = &'static Fournisseur> + '_ {
    FOURNISSEURS
        .iter()
        .filter(move |p| p.domaines.contains(&t.domaine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registre_donnees::REGISTRE;
    use std::collections::BTreeSet;

    /// R-RG14 : chaque table « données personnelles » est couverte par au moins un fournisseur
    /// ou listée « hors extrait, raison ».
    #[test]
    fn chaque_table_de_donnees_personnelles_est_couverte() {
        let non_couvertes: Vec<_> = REGISTRE
            .iter()
            .filter(|t| t.donnees_personnelles)
            .filter(|t| hors_extrait(t).is_none() && fournisseurs_de(t).next().is_none())
            .map(|t| format!("{} ({})", t.nom, t.domaine))
            .collect();
        assert!(
            non_couvertes.is_empty(),
            "tables sans fournisseur d'extrait ni mention « hors extrait » (R-RG14) : {non_couvertes:?}"
        );
    }

    #[test]
    fn un_fournisseur_ne_declare_que_des_domaines_existants() {
        let domaines: BTreeSet<_> = REGISTRE.iter().map(|t| t.domaine).collect();
        let codes: BTreeSet<_> = FOURNISSEURS.iter().map(|p| p.code).collect();
        assert_eq!(
            codes.len(),
            FOURNISSEURS.len(),
            "code de fournisseur en double"
        );
        for p in FOURNISSEURS {
            for d in p.domaines {
                assert!(domaines.contains(d), "{} : domaine inconnu « {d} »", p.code);
            }
        }
    }
}
