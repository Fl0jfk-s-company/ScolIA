//! Logique de l'écran « Demandes d'emploi du temps » (pure, sans Leptos ni réseau, testée en natif) : libellés, tons,
//! résumé d'une demande, actions possibles. Le serveur reste l'autorité (droits, contrôles, application).

use ent_web_api::{ConflitDemandeApi, DemandeApi};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::temps::{date_complete, heure_courte};

pub fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "deplacement" => "Déplacement d'une séance",
        "echange" => "Échange de séance avec un collègue",
        "salle" => "Changement de salle",
        "rattrapage" => "Séance de rattrapage",
        _ => "Demande",
    }
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "en_attente_collegue" => "En attente du collègue",
        "en_attente_adjoint" => "En attente de l'adjoint",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "annulee" => "Retirée",
        _ => "État inconnu",
    }
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "acceptee" => TonEtat::Ok,
        "refusee" => TonEtat::Mal,
        "en_attente_collegue" | "en_attente_adjoint" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Une phrase qui dit ce qui est demandé (jamais d'identifiant brut affiché).
pub fn resume(d: &DemandeApi) -> String {
    let horaire = match (d.heure_debut, d.heure_fin) {
        (Some(a), Some(b)) => {
            let (a, b) = (a.format("%H:%M").to_string(), b.format("%H:%M").to_string());
            format!(" de {} à {}", heure_courte(&a), heure_courte(&b))
        }
        _ => String::new(),
    };
    match d.nature.as_str() {
        "deplacement" | "rattrapage" => match d.nouveau_jour {
            Some(j) => format!(
                "{} : le {}{horaire}",
                libelle_nature(&d.nature),
                date_complete(j).to_lowercase()
            ),
            None => libelle_nature(&d.nature).to_string(),
        },
        "salle" => "Changement de salle pour une séance".to_string(),
        "echange" => "Échange d'une séance avec celle d'un collègue".to_string(),
        _ => libelle_nature(&d.nature).to_string(),
    }
}

/// Le demandeur peut retirer sa demande tant qu'elle n'est pas décidée.
pub fn peut_annuler(d: &DemandeApi, moi: Uuid) -> bool {
    d.demandeur_user_id == moi
        && matches!(
            d.etat.as_str(),
            "en_attente_collegue" | "en_attente_adjoint"
        )
}

/// Le collègue peut répondre à l'échange qu'on lui propose.
pub fn peut_repondre(d: &DemandeApi, moi: Uuid) -> bool {
    d.etat == "en_attente_collegue" && d.collegue_user_id == Some(moi)
}

/// Ce que le professeur doit faire en premier : les échanges qu'on lui propose, puis ses demandes en attente, puis le reste
/// (le plus récent d'abord dans chaque groupe).
pub fn trier(mut l: Vec<DemandeApi>, moi: Uuid) -> Vec<DemandeApi> {
    let rang = |d: &DemandeApi| {
        if peut_repondre(d, moi) {
            0
        } else if matches!(
            d.etat.as_str(),
            "en_attente_collegue" | "en_attente_adjoint"
        ) {
            1
        } else {
            2
        }
    };
    l.sort_by(|a, b| rang(a).cmp(&rang(b)).then(b.cree_le.cmp(&a.cree_le)));
    l
}

/// Message d'un conflit renvoyé à l'adjoint ; le code technique n'est jamais affiché seul.
pub fn libelle_conflit(c: &ConflitDemandeApi) -> String {
    let base = match c.code.as_str() {
        "lieu_occupe" => "la salle est déjà occupée",
        "intervenant_occupe" => "le professeur a déjà un cours à ce moment",
        "public_occupe" => "la classe ou le groupe a déjà un cours à ce moment",
        "lieu_ferme" | "lieu_indisponible" => "la salle est fermée ou indisponible",
        "capacite" => "la salle est trop petite",
        "seance_passee" => "la séance est déjà passée",
        "creneau_deja_ce_jour" => "ce cours a déjà une séance ce jour-là",
        _ => "un contrôle de l'emploi du temps n'est pas satisfait",
    };
    let gravite = if c.dur { "Bloquant" } else { "À vérifier" };
    if c.nombre > 1 {
        format!("{gravite} : {base} ({} fois)", c.nombre)
    } else {
        format!("{gravite} : {base}")
    }
}

pub const MOTIF_MAX: usize = 300;

/// Un refus exige un motif (le serveur le contrôle aussi).
pub fn valider_refus(motif: &str) -> Result<String, String> {
    let m = motif.trim();
    if m.is_empty() {
        return Err("Indiquez le motif du refus : le professeur le recevra.".to_string());
    }
    if m.chars().count() > MOTIF_MAX {
        return Err(format!(
            "Le motif ne peut pas dépasser {MOTIF_MAX} caractères."
        ));
    }
    Ok(m.to_string())
}

/// Natures qu'un professeur peut déposer (EDT-180 à 183).
pub const NATURES_DEPOT: [(&str, &str); 4] = [
    ("salle", "Une autre salle"),
    ("deplacement", "Déplacer ce cours"),
    ("echange", "Échanger avec un collègue"),
    ("rattrapage", "Une séance de rattrapage"),
];

/// Ne garde que les champs de la nature choisie, et dit ce qui manque.
pub fn forme_depot(
    mut d: ent_web_api::DepotDemandeApi,
) -> Result<ent_web_api::DepotDemandeApi, String> {
    if d.seance_id.is_nil() {
        return Err("Choisissez le cours concerné.".to_string());
    }
    let creneau = matches!(d.nature.as_str(), "deplacement" | "rattrapage");
    if !creneau {
        (d.nouveau_jour, d.heure_debut, d.heure_fin) = (None, None, None);
    }
    if d.nature != "salle" {
        d.lieu_id = None;
    }
    if d.nature != "echange" {
        d.collegue_seance_id = None;
    }
    let manque = match d.nature.as_str() {
        "deplacement" | "rattrapage" => match (d.nouveau_jour, d.heure_debut, d.heure_fin) {
            (Some(_), Some(a), Some(b)) if b > a => None,
            _ => Some("Indiquez le jour, l'heure de début et l'heure de fin."),
        },
        "salle" => d.lieu_id.is_none().then_some("Choisissez la salle."),
        "echange" => d
            .collegue_seance_id
            .is_none()
            .then_some("Choisissez le cours du collègue."),
        _ => Some("Choisissez ce que vous demandez."),
    };
    match manque {
        Some(m) => Err(m.to_string()),
        None => Ok(d),
    }
}

#[cfg(test)]
mod depot_tests {
    use super::*;

    #[test]
    fn la_nature_decide_des_champs() {
        let base = ent_web_api::DepotDemandeApi {
            nature: "salle".into(),
            seance_id: Uuid::from_u128(1),
            nouveau_jour: chrono::NaiveDate::from_ymd_opt(2027, 3, 1),
            heure_debut: None,
            heure_fin: None,
            lieu_id: None,
            collegue_seance_id: None,
            raison: None,
        };
        assert!(forme_depot(base.clone()).is_err(), "salle non choisie");
        let ok = forme_depot(ent_web_api::DepotDemandeApi {
            lieu_id: Some(Uuid::from_u128(2)),
            ..base
        })
        .unwrap();
        assert_eq!(
            ok.nouveau_jour, None,
            "le jour n'est pas envoyé pour une salle"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, NaiveTime, Utc};

    fn demande(nature: &str, etat: &str) -> DemandeApi {
        DemandeApi {
            id: Uuid::nil(),
            nature: nature.into(),
            demandeur_user_id: Uuid::from_u128(1),
            seance_id: Uuid::nil(),
            nouveau_jour: NaiveDate::from_ymd_opt(2026, 12, 14),
            heure_debut: NaiveTime::from_hms_opt(14, 0, 0),
            heure_fin: NaiveTime::from_hms_opt(15, 0, 0),
            lieu_id: None,
            collegue_user_id: Some(Uuid::from_u128(2)),
            collegue_accepte: None,
            raison: None,
            etat: etat.into(),
            decision_motif: None,
            auto: false,
            cree_le: Utc::now(),
            precisions: Vec::new(),
        }
    }

    #[test]
    fn resume_dit_le_jour_et_l_horaire() {
        let r = resume(&demande("deplacement", "en_attente_adjoint"));
        assert!(
            r.contains("14:00") && r.contains("15:00") && r.contains("décembre"),
            "{r}"
        );
        assert!(!r.contains("0000"));
    }

    #[test]
    fn actions_selon_la_personne_et_l_etat() {
        let moi = Uuid::from_u128(1);
        let collegue = Uuid::from_u128(2);
        let d = demande("echange", "en_attente_collegue");
        assert!(peut_annuler(&d, moi) && !peut_annuler(&d, collegue));
        assert!(peut_repondre(&d, collegue) && !peut_repondre(&d, moi));
        let close = demande("echange", "refusee");
        assert!(!peut_annuler(&close, moi) && !peut_repondre(&close, collegue));
    }

    #[test]
    fn echanges_proposes_d_abord_puis_en_attente_puis_le_reste() {
        let collegue = Uuid::from_u128(2);
        let l = trier(
            vec![
                demande("salle", "acceptee"),
                demande("salle", "en_attente_adjoint"),
                demande("echange", "en_attente_collegue"),
            ],
            collegue,
        );
        assert_eq!(l[0].etat, "en_attente_collegue");
        assert_eq!(l[1].etat, "en_attente_adjoint");
        assert_eq!(l[2].etat, "acceptee");
    }

    #[test]
    fn refus_sans_motif_refuse_et_motif_borne() {
        assert!(valider_refus("   ").is_err());
        assert!(valider_refus(&"x".repeat(301)).is_err());
        assert_eq!(
            valider_refus("  Salle indisponible ").unwrap(),
            "Salle indisponible"
        );
    }

    #[test]
    fn conflits_en_francais_sans_code_brut() {
        let c = ConflitDemandeApi {
            code: "lieu_occupe".into(),
            dur: true,
            nombre: 1,
        };
        assert_eq!(libelle_conflit(&c), "Bloquant : la salle est déjà occupée");
        let inconnu = ConflitDemandeApi {
            code: "zzz_interne".into(),
            dur: false,
            nombre: 2,
        };
        let t = libelle_conflit(&inconnu);
        assert!(!t.contains("zzz_interne") && t.contains("2 fois"));
    }

    #[test]
    fn libelles_de_tous_les_etats() {
        for e in [
            "en_attente_collegue",
            "en_attente_adjoint",
            "acceptee",
            "refusee",
            "annulee",
        ] {
            assert_ne!(libelle_etat(e), "État inconnu");
        }
    }
}
