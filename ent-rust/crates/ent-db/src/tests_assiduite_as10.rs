//! Socle 12, lot AS10 (appel hors ligne : lot d'opérations idempotent, conflits). Réf. : `12_ASSIDUITE.md` §9.4 ; R-AS9 à R-AS11 ;
//! CA-06, CA-07, CA-45, CA-47. Sans `ENT_DATABASE_URL` : ignorés par absence de base (le test échoue en CI, qui fournit Postgres).

use super::*;
use crate::assiduite_as10::{LotHorsLigne, OperationHorsLigne, TrancherConflit, ValiderLot};
use chrono::{NaiveDate, NaiveTime, Utc};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

fn t(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

async fn appel_ouvert(ent: &PgEnt, cast: &LaboCast, jour: NaiveDate) -> Uuid {
    let c = ent
        .seed_creneau_du_jour(
            cast.etablissement_id,
            "4B",
            "AS10",
            cast.prof.user_id,
            jour,
            t(8, 0),
            t(9, 0),
            None,
        )
        .await
        .expect("créneau")
        .id;
    ent.ouvrir_appel(cast.etablissement_id, c, jour, cast.prof.user_id, "prof")
        .await
        .expect("ouvrir")
        .0
        .id
}

fn op(eleve: Uuid, etat: &str, base: Option<i32>) -> OperationHorsLigne {
    OperationHorsLigne {
        operation_id: Uuid::new_v4(),
        eleve_id: eleve,
        etat: etat.into(),
        minutes: None,
        lieu_code: None,
        saisie_appareil_le: Utc::now(),
        version_base: base,
    }
}

fn lot(operations: Vec<OperationHorsLigne>) -> LotHorsLigne {
    LotHorsLigne {
        operations,
        valider: None,
    }
}

#[tokio::test]
async fn as10_lot_idempotent_conflits_et_decision() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (prof, cpe) = (cast.prof.user_id, cast.cpe.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let appel = appel_ouvert(&ent, &cast, jour).await;
    let lu = ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap();
    assert!(lu.lignes.len() >= 3, "4B a au moins trois élèves");
    let (a, b, c) = (
        lu.lignes[0].clone(),
        lu.lignes[1].clone(),
        lu.lignes[2].clone(),
    );

    // Droits relus : ni la famille, ni un professeur d'une autre classe n'envoient un lot.
    for (u, r) in [
        (cast.parent_lea.user_id, "parent"),
        (cast.profs[1].user_id, "prof"),
    ] {
        let res = ent
            .appel_lot_hors_ligne_for_actor(
                etab,
                appel,
                u,
                r,
                lot(vec![op(a.eleve_id, "absent", Some(a.version))]),
            )
            .await;
        assert!(matches!(res, Err(EntDbError::Forbidden)), "{r}");
    }
    assert!(matches!(
        ent.appel_lot_hors_ligne_for_actor(etab, appel, prof, "prof", lot(vec![]))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // Un lot : deux gestes propres + un état inconnu (refusé). Appliqués une fois, historisés au canal hors ligne.
    let o1 = op(a.eleve_id, "absent", Some(a.version));
    let o2 = op(b.eleve_id, "retard", Some(b.version));
    let o3 = op(c.eleve_id, "dort", Some(c.version));
    let reponse = ent
        .appel_lot_hors_ligne_for_actor(
            etab,
            appel,
            prof,
            "prof",
            lot(vec![o1.clone(), o2.clone(), o3.clone()]),
        )
        .await
        .unwrap();
    let par_id = |id: Uuid| {
        reponse
            .resultats
            .iter()
            .find(|r| r.operation_id == id)
            .unwrap()
            .clone()
    };
    assert_eq!(par_id(o1.operation_id).resultat, "appliquee");
    assert_eq!(par_id(o2.operation_id).resultat, "appliquee");
    assert_eq!(
        (
            par_id(o3.operation_id).resultat.as_str(),
            par_id(o3.operation_id).raison_code.as_deref()
        ),
        ("refusee", Some("saisie_invalide"))
    );
    let apres = ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap();
    assert_eq!(
        apres
            .lignes
            .iter()
            .find(|l| l.eleve_id == a.eleve_id)
            .unwrap()
            .etat,
        "absent"
    );
    let histo = ent
        .historique_ligne_for_actor(etab, appel, a.eleve_id, prof, "prof")
        .await
        .unwrap();
    assert!(histo.iter().any(|h| h.canal == "hors_ligne"));

    // CA-45 : le même lot reçu deux fois rend les mêmes résultats, sans nouvelle écriture.
    let n_avant = histo.len();
    let rejeu = ent
        .appel_lot_hors_ligne_for_actor(
            etab,
            appel,
            prof,
            "prof",
            lot(vec![o1.clone(), o2.clone()]),
        )
        .await
        .unwrap();
    assert!(rejeu
        .resultats
        .iter()
        .all(|r| r.rejouee && r.resultat == "appliquee"));
    assert_eq!(
        ent.historique_ligne_for_actor(etab, appel, a.eleve_id, prof, "prof")
            .await
            .unwrap()
            .len(),
        n_avant
    );
    // Un identifiant réutilisé pour un autre élève est une erreur de l'appareil.
    let mut faux = o1.clone();
    faux.eleve_id = b.eleve_id;
    assert!(matches!(
        ent.appel_lot_hors_ligne_for_actor(etab, appel, prof, "prof", lot(vec![faux]))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // R-AS10 : la ligne de B a changé depuis la version de base (la vie scolaire l'a localisé) : « absent » hors ligne ne gagne pas.
    ent.pointer_ligne_v2(
        etab,
        appel,
        b.eleve_id,
        prof,
        "prof",
        SaisieLigne {
            etat: "localise".into(),
            minutes: None,
            lieu_code: Some("infirmerie".into()),
        },
        "web",
    )
    .await
    .unwrap();
    let o4 = op(b.eleve_id, "absent", Some(b.version));
    // Autre cas : la ligne de A est passée à « présent » côté serveur, l'appareil dit « retard » : conflit à trancher.
    ent.pointer_ligne_v2(
        etab,
        appel,
        a.eleve_id,
        prof,
        "prof",
        SaisieLigne {
            etat: "present".into(),
            minutes: None,
            lieu_code: None,
        },
        "web",
    )
    .await
    .unwrap();
    let mut o5 = op(a.eleve_id, "retard", Some(a.version));
    o5.minutes = Some(7);
    let r2 = ent
        .appel_lot_hors_ligne_for_actor(
            etab,
            appel,
            prof,
            "prof",
            lot(vec![o4.clone(), o5.clone()]),
        )
        .await
        .unwrap();
    let get = |id: Uuid| {
        r2.resultats
            .iter()
            .find(|r| r.operation_id == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        (
            get(o4.operation_id).resultat.as_str(),
            get(o4.operation_id).raison_code.as_deref()
        ),
        ("compatible", Some("constat_adulte_gagne"))
    );
    assert_eq!(
        (
            get(o5.operation_id).resultat.as_str(),
            get(o5.operation_id).raison_code.as_deref()
        ),
        ("conflit", Some("ligne_modifiee"))
    );
    assert_eq!(
        ent.appel_v2_lu(etab, appel, prof, "prof")
            .await
            .unwrap()
            .lignes
            .iter()
            .find(|l| l.eleve_id == a.eleve_id)
            .unwrap()
            .etat,
        "present"
    );

    // La vie scolaire voit le conflit (pas le professeur) et le tranche une seule fois, avec un motif pour appliquer.
    assert!(matches!(
        ent.appel_conflits_for_actor(etab, prof, "prof").await,
        Err(EntDbError::Forbidden)
    ));
    let conflits = ent
        .appel_conflits_for_actor(etab, cpe, "cpe")
        .await
        .unwrap();
    let mien = conflits
        .iter()
        .find(|x| x.operation_id == o5.operation_id)
        .expect("conflit visible");
    assert_eq!(
        (mien.etat_propose.as_str(), mien.raison_code.as_str()),
        ("retard", "ligne_modifiee")
    );
    assert!(!mien.eleve_nom.is_empty());
    let sans_motif = TrancherConflit {
        decision: "appliquer".into(),
        motif: None,
    };
    assert!(matches!(
        ent.appel_conflit_trancher_for_actor(etab, cpe, "cpe", o5.operation_id, sans_motif)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.appel_conflit_trancher_for_actor(
            etab,
            prof,
            "prof",
            o5.operation_id,
            TrancherConflit {
                decision: "ecarter".into(),
                motif: None
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    ent.appel_conflit_trancher_for_actor(
        etab,
        cpe,
        "cpe",
        o5.operation_id,
        TrancherConflit {
            decision: "appliquer".into(),
            motif: Some("arrivée constatée à 8 h 07".into()),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.appel_v2_lu(etab, appel, prof, "prof")
            .await
            .unwrap()
            .lignes
            .iter()
            .find(|l| l.eleve_id == a.eleve_id)
            .unwrap()
            .etat,
        "retard"
    );
    assert!(matches!(
        ent.appel_conflit_trancher_for_actor(
            etab,
            cpe,
            "cpe",
            o5.operation_id,
            TrancherConflit {
                decision: "ecarter".into(),
                motif: None
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(ent
        .appel_conflits_for_actor(etab, cpe, "cpe")
        .await
        .unwrap()
        .iter()
        .all(|x| x.operation_id != o5.operation_id));

    // « Appel fait » demandé dans le lot : validé après les opérations, canal hors ligne ; ensuite un autre geste = conflit, pas d'écriture.
    let mut avec_validation = lot(vec![op(c.eleve_id, "present", Some(c.version))]);
    avec_validation.valider = Some(ValiderLot {
        confirme_non_pointes: true,
    });
    let r3 = ent
        .appel_lot_hors_ligne_for_actor(etab, appel, prof, "prof", avec_validation)
        .await
        .unwrap();
    assert!(r3.valide);
    let tard = op(c.eleve_id, "absent", Some(c.version));
    let r4 = ent
        .appel_lot_hors_ligne_for_actor(etab, appel, prof, "prof", lot(vec![tard.clone()]))
        .await
        .unwrap();
    assert_eq!(
        r4.resultats[0].resultat, "compatible",
        "présent constaté : « absent » ne gagne pas"
    );

    // R-AS11 : un appel de plus d'un jour n'accepte plus d'opération hors ligne.
    sqlx::query("UPDATE ent_appel SET jour = jour - 3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(appel)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let vieux = ent
        .appel_lot_hors_ligne_for_actor(
            etab,
            appel,
            cpe,
            "cpe",
            lot(vec![op(c.eleve_id, "present", None)]),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            vieux.resultats[0].resultat.as_str(),
            vieux.resultats[0].raison_code.as_deref()
        ),
        ("refusee", Some("trop_ancienne"))
    );
}

#[tokio::test]
async fn as10_preparation_du_jour_sans_ouvrir_d_appel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = cast.prof.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let c = ent
        .seed_creneau_du_jour(
            etab,
            "4B",
            "AS10 prépa",
            prof,
            jour,
            t(10, 0),
            t(11, 0),
            None,
        )
        .await
        .expect("créneau")
        .id;

    let listes = ent
        .appels_a_preparer_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    let mien = listes
        .iter()
        .find(|l| l.creneau_id == c)
        .expect("ma séance du jour");
    assert!(mien.eleves.len() >= 3 && mien.eleves.iter().all(|e| !e.eleve_label.is_empty()));

    // Un autre professeur ne reçoit pas cette liste ; une famille est refusée.
    let autres = ent
        .appels_a_preparer_for_actor(etab, cast.profs[1].user_id, "prof")
        .await
        .unwrap();
    assert!(autres.iter().all(|l| l.creneau_id != c));
    assert!(matches!(
        ent.appels_a_preparer_for_actor(etab, cast.parent_lea.user_id, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Préparer n'ouvre rien : aucun appel n'existe tant que le professeur ne l'a pas demandé.
    assert!(ent
        .appels
        .get_by_creneau_jour(etab, c, jour)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn as10_validation_hors_ligne_tous_presents() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = cast.prof.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let appel = appel_ouvert(&ent, &cast, jour).await;
    let lot = LotHorsLigne {
        operations: Vec::new(),
        valider: Some(ValiderLot {
            confirme_non_pointes: false,
        }),
    };
    let r = ent
        .appel_lot_hors_ligne_for_actor(etab, appel, prof, "prof", lot)
        .await
        .unwrap();
    assert!(r.valide && r.resultats.is_empty());
}

#[tokio::test]
async fn as10_journal_des_gestes_efface_apres_trois_mois() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = cast.prof.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let appel = appel_ouvert(&ent, &cast, jour).await;
    let lu = ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap();
    let (a, b) = (lu.lignes[0].clone(), lu.lignes[1].clone());
    let (vieux, recent) = (
        op(a.eleve_id, "absent", Some(a.version)),
        op(b.eleve_id, "absent", Some(b.version)),
    );
    ent.appel_lot_hors_ligne_for_actor(
        etab,
        appel,
        prof,
        "prof",
        lot(vec![vieux.clone(), recent.clone()]),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE ent_appel_operation SET recue_le = now() - interval '4 months' WHERE etablissement_id = $1 AND operation_id = $2")
        .bind(etab)
        .bind(vieux.operation_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent.purger_operations_appel_partout().await.unwrap() >= 1);
    let restants: Vec<Uuid> = sqlx::query_scalar("SELECT operation_id FROM ent_appel_operation WHERE etablissement_id = $1 AND appel_id = $2")
        .bind(etab)
        .bind(appel)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(restants, vec![recent.operation_id]);
}
