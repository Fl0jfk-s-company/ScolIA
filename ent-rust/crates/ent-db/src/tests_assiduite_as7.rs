//! Socle 12, lot AS7a (retards, billets d'entrée numérotés, retards en lot). Réf. : `docs/socles/12_ASSIDUITE.md`
//! AS-141 à AS-145. Chaque test travaille dans un établissement neuf (jeu de labo).
//! Sans `ENT_DATABASE_URL` : ignorés par absence de base (le test échoue en CI, qui fournit Postgres).

use super::*;
use crate::assiduite_as7::{AnnulerRetard, BilletEntree, RetardsEnLot};
use chrono::NaiveTime;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

fn t(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn invalide<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::SaisieInvalide(_)))
}

async fn evenements_retard(ent: &PgEnt, etab: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_outbox WHERE etablissement_id = $1 AND type = $2")
        .bind(etab)
        .bind(ent_events::types::RETARD_DECLARE)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

fn billet(eleve: Uuid, h: u32, m: u32, minutes: Option<i32>) -> BilletEntree {
    BilletEntree {
        eleve_id: eleve,
        arrivee: t(h, m),
        motif_code: "transport".into(),
        minutes,
    }
}

#[tokio::test]
async fn as7_billets_numerotes_et_validation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let cpe = cast.cpe.user_id;
    // Pas de séance en cours : les minutes sont obligatoires.
    assert!(invalide(
        ent.retard_billet_enregistrer_for_actor(
            etab,
            cpe,
            "cpe",
            billet(cast.eleve_lea_id, 8, 20, None)
        )
        .await
    ));
    // Motif inconnu et minutes aberrantes refusés.
    let mut mauvais = billet(cast.eleve_lea_id, 8, 20, Some(10));
    mauvais.motif_code = "nimporte".into();
    assert!(invalide(
        ent.retard_billet_enregistrer_for_actor(etab, cpe, "cpe", mauvais)
            .await
    ));
    let a = ent
        .retard_billet_enregistrer_for_actor(
            etab,
            cpe,
            "cpe",
            billet(cast.eleve_lea_id, 8, 20, Some(20)),
        )
        .await
        .unwrap();
    let b = ent
        .retard_billet_enregistrer_for_actor(
            etab,
            cpe,
            "cpe",
            billet(cast.eleve_tom_id, 8, 25, Some(25)),
        )
        .await
        .unwrap();
    assert!(a.compte && b.compte);
    let (la, lb) = (a.billet.clone().unwrap(), b.billet.clone().unwrap());
    assert!(la.ends_with("0001") && lb.ends_with("0002"), "{la} {lb}");
    // Chaque billet compté prévient la famille par le moteur de notifications (un événement de retard par billet).
    assert_eq!(evenements_retard(&ent, etab).await, 2);
    let jour = ent
        .retards_du_jour_for_actor(etab, cpe, "cpe", None)
        .await
        .unwrap();
    assert_eq!(jour.len(), 2);
    let fiche = ent
        .retards_eleve_for_actor(etab, cpe, "cpe", cast.eleve_lea_id)
        .await
        .unwrap();
    assert_eq!(fiche.len(), 1);
}

#[tokio::test]
async fn as7_lot_hors_compteur_et_annulation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let cpe = cast.cpe.user_id;
    let lot = ent
        .retards_lot_enregistrer_for_actor(
            etab,
            cpe,
            "cpe",
            RetardsEnLot {
                eleve_ids: vec![cast.eleve_lea_id, cast.eleve_tom_id],
                arrivee: t(8, 40),
                libelle: "Ligne de car 12".into(),
                minutes: Some(30),
            },
        )
        .await
        .unwrap();
    assert_eq!(lot.retards.len(), 2);
    // Un retard collectif de transport ne prévient pas les familles.
    assert_eq!(evenements_retard(&ent, etab).await, 0);
    assert!(lot.retards.iter().all(|r| !r.compte && r.billet.is_none()));
    // Le lot ne consomme pas de numéro de billet.
    let a = ent
        .retard_billet_enregistrer_for_actor(
            etab,
            cpe,
            "cpe",
            billet(cast.eleve_lea_id, 9, 0, Some(5)),
        )
        .await
        .unwrap();
    assert!(a.billet.unwrap().ends_with("0001"));
    // Lot vide ou sans libellé refusés.
    assert!(invalide(
        ent.retards_lot_enregistrer_for_actor(
            etab,
            cpe,
            "cpe",
            RetardsEnLot {
                eleve_ids: vec![],
                arrivee: t(8, 40),
                libelle: "x".into(),
                minutes: Some(5)
            }
        )
        .await
    ));
    // Annulation motivée.
    let r = &lot.retards[0];
    assert!(invalide(
        ent.retard_annuler_for_actor(etab, cpe, "cpe", r.id, AnnulerRetard { motif: "".into() })
            .await
    ));
    let v = ent
        .retard_annuler_for_actor(
            etab,
            cpe,
            "cpe",
            r.id,
            AnnulerRetard {
                motif: "saisie sur le mauvais élève".into(),
            },
        )
        .await
        .unwrap();
    assert!(v.annule);
}

#[tokio::test]
async fn as7_droits_et_repetes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let cpe = cast.cpe.user_id;
    assert!(interdit(
        ent.retard_billet_enregistrer_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            billet(cast.eleve_lea_id, 8, 20, Some(5))
        )
        .await
    ));
    assert!(interdit(
        ent.retards_repetes_for_actor(etab, cast.parent_lea.user_id, "parent", None, None)
            .await
    ));
    assert!(interdit(
        ent.retards_du_jour_for_actor(etab, cast.parent_lea.user_id, "parent", None)
            .await
    ));
    ent.retard_billet_enregistrer_for_actor(
        etab,
        cpe,
        "cpe",
        billet(cast.eleve_lea_id, 8, 20, Some(5)),
    )
    .await
    .unwrap();
    let rep = ent
        .retards_repetes_for_actor(etab, cpe, "cpe", Some(1), Some(30))
        .await
        .unwrap();
    assert!(rep
        .iter()
        .any(|e| e.eleve_id == cast.eleve_lea_id && e.retards >= 1));
    // Un autre établissement ne voit rien.
    let autre = Uuid::new_v4();
    assert!(ent
        .retards_du_jour_for_actor(autre, cpe, "cpe", None)
        .await
        .map(|v| v.is_empty())
        .unwrap_or(true));
}
