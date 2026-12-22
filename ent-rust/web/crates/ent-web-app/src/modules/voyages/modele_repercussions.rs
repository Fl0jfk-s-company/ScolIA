//! Répercussions du cœur sur une sortie (lot V7a) : lecture lisible. **Aucune règle métier** : ce que le cœur change
//! (départ, décès, changement de classe), les décisions admises et leurs effets sont ceux du serveur. Aucun motif de
//! départ ni cause de décès n'est lu ni affiché.

use ent_types::voyages::{ParticipantDto, RepercussionDto};

use super::modele_jour_j::nom_de;
use crate::noyau::temps::date_heure_paris;

pub fn libelle_effet(effet: &str) -> &'static str {
    match effet {
        "participant_retire" => "Retiré de la liste automatiquement",
        "garder_ou_retirer" => "À vous de décider : garder ou retirer l'élève",
        _ => "Changement",
    }
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "appliquee" => "Appliquée",
        "a_traiter" => "À traiter",
        "traitee" => "Traitée",
        "ecartee" => "Écartée",
        _ => "—",
    }
}

pub fn libelle_decision(decision: &str) -> &'static str {
    match decision {
        "garder" => "Gardé",
        "retirer" => "Retiré",
        "ecarter" => "Écarté",
        _ => "—",
    }
}

/// Une répercussion à décider par le porteur.
pub fn a_traiter(r: &RepercussionDto) -> bool {
    r.mode == "tache" && r.etat == "a_traiter"
}

/// Nombre de tâches en attente (annonce en tête de section).
pub fn nombre_a_traiter(l: &[RepercussionDto]) -> usize {
    l.iter().filter(|r| a_traiter(r)).count()
}

pub fn ligne(r: &RepercussionDto, participants: &[ParticipantDto]) -> String {
    let mut s = format!(
        "{} · {} · {}",
        date_heure_paris(r.cree_le),
        nom_de(participants, r.participant_id),
        libelle_effet(&r.effet)
    );
    s.push_str(&format!(" · {}", libelle_etat(&r.etat)));
    if let Some(d) = r.decision.as_deref() {
        s.push_str(&format!(" ({})", libelle_decision(d)));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    fn rep(mode: &str, etat: &str, effet: &str, decision: Option<&str>) -> RepercussionDto {
        RepercussionDto {
            id: Uuid::nil(),
            participant_id: Uuid::from_u128(1),
            eleve_id: Uuid::nil(),
            evenement_type: "scolarite.classe_changed".into(),
            effet: effet.into(),
            mode: mode.into(),
            etat: etat.into(),
            decision: decision.map(Into::into),
            cree_le: Utc.with_ymd_and_hms(2027, 3, 1, 9, 0, 0).unwrap(),
            traitee_le: None,
        }
    }

    #[test]
    fn taches_a_decider_et_lignes_lisibles() {
        let l = vec![
            rep("tache", "a_traiter", "garder_ou_retirer", None),
            rep("auto", "appliquee", "participant_retire", None),
            rep("tache", "traitee", "garder_ou_retirer", Some("garder")),
        ];
        assert_eq!(nombre_a_traiter(&l), 1);
        let p = vec![ParticipantDto {
            id: Uuid::from_u128(1),
            eleve_id: Uuid::nil(),
            nom: "Potter".into(),
            prenom: "Harry".into(),
            classe: None,
            etat: "inscrit".into(),
            en_attente_direction: false,
        }];
        let t = ligne(&l[2], &p);
        assert!(t.contains("Harry Potter") && t.contains("Traitée") && t.contains("(Gardé)"));
        assert!(ligne(&l[1], &p).contains("automatiquement"));
        assert!(ligne(&l[0], &[]).contains("Élève inconnu"));
    }
}
