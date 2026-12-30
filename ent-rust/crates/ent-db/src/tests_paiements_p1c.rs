//! Socle 25, lot P1c : bordereaux de remise de chèques (PAY-160). Migration 5502.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use ent_auth::Role;
use ent_types::finances::ReglementBody;
use ent_types::paiements_caisse::*;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_mail_dry_run();
        })
        .await,
    )
}

async fn reglement(ent: &PgEnt, c: &LaboCast, moyen: &str, montant: i64) -> Uuid {
    ent.enregistrer_reglement_for_actor(
        c.etablissement_id,
        c.compta.user_id,
        Role::Compta.as_str(),
        &ReglementBody {
            foyer_id: c.foyer_lea_id,
            montant_centimes: montant,
            moyen: moyen.into(),
            reference: None,
            recu_le: None,
        },
    )
    .await
    .expect("règlement")
    .id
}

#[tokio::test]
async fn remise_de_cheques_total_recalcule_et_chaque_cheque_une_seule_fois() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let (a, b, esp) = (
        reglement(&ent, &c, "cheque", 12_000).await,
        reglement(&ent, &c, "cheque", 30_050).await,
        reglement(&ent, &c, "especes", 500).await,
    );
    // Vide, doublon, espèces, règlement inconnu : refusés.
    assert!(ent
        .creer_remise_for_actor(
            etab,
            u,
            r,
            &CreerRemiseBody {
                reglement_ids: vec![]
            }
        )
        .await
        .is_err());
    assert!(ent
        .creer_remise_for_actor(
            etab,
            u,
            r,
            &CreerRemiseBody {
                reglement_ids: vec![a, a]
            }
        )
        .await
        .is_err());
    assert!(ent
        .creer_remise_for_actor(
            etab,
            u,
            r,
            &CreerRemiseBody {
                reglement_ids: vec![a, esp]
            }
        )
        .await
        .is_err());
    assert!(ent
        .creer_remise_for_actor(
            etab,
            u,
            r,
            &CreerRemiseBody {
                reglement_ids: vec![a, Uuid::new_v4()]
            }
        )
        .await
        .is_err());
    // Le bordereau : nombre et total calculés par le serveur.
    let rem = ent
        .creer_remise_for_actor(
            etab,
            u,
            r,
            &CreerRemiseBody {
                reglement_ids: vec![a, b],
            },
        )
        .await
        .expect("remise");
    assert_eq!((rem.nombre, rem.total_centimes), (2, 42_050));
    assert!(matches!(
        ent.creer_remise_for_actor(
            etab,
            u,
            r,
            &CreerRemiseBody {
                reglement_ids: vec![b]
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let lu = ent.remise_for_actor(etab, u, r, rem.id).await.unwrap();
    assert_eq!(lu.reglement_ids.len(), 2);
    // Numéros continus ; lecture ; droits ; autre établissement.
    let c3 = reglement(&ent, &c, "cheque", 1_000).await;
    let r2 = ent
        .creer_remise_for_actor(
            etab,
            u,
            r,
            &CreerRemiseBody {
                reglement_ids: vec![c3],
            },
        )
        .await
        .unwrap();
    assert_eq!(r2.numero, rem.numero + 1);
    assert_eq!(
        ent.remises_for_actor(etab, u, r).await.unwrap()[0].id,
        r2.id
    );
    assert!(matches!(
        ent.remises_for_actor(etab, c.prof.user_id, Role::Prof.as_str())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let (_, autre) = labo().await.unwrap();
    assert!(ent
        .remise_for_actor(autre.etablissement_id, autre.compta.user_id, r, rem.id)
        .await
        .is_err());
    // Gardes SQL : ajout seul ; un bordereau incohérent avec ses lignes est refusé à la validation.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_fin_remise SET total_centimes = 1 WHERE id = $1")
            .bind(rem.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_remise_ligne WHERE remise_id = $1")
            .bind(rem.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "INSERT INTO ent_fin_remise (id, etablissement_id, numero, nombre, total_centimes, cree_par) VALUES ($1, $2, 99999, 3, 100, $3)")
        .bind(Uuid::new_v4()).bind(etab).bind(u).execute(pool).await.is_err(), "nombre et total sans lignes");
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'paiements.remise_cheques' AND payload::text ~* 'centimes|montant'")
        .bind(etab).fetch_one(pool).await.unwrap();
    assert_eq!(n, 0);
}

/// Un chèque ancien reste proposé à la remise même si 200 règlements plus récents l'ont chassé de la liste générale.
#[tokio::test]
async fn un_cheque_ancien_reste_propose_a_la_remise() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let (ancien, second) = (
        reglement(&ent, &c, "cheque", 12_000).await,
        reglement(&ent, &c, "cheque", 3_000).await,
    );
    let esp = reglement(&ent, &c, "especes", 500).await;
    for _ in 0..201 {
        reglement(&ent, &c, "virement", 100).await;
    }
    assert!(
        !ent.reglements_for_actor(etab, u, r, None)
            .await
            .unwrap()
            .iter()
            .any(|x| x.id == ancien),
        "hors de la liste générale"
    );
    let ids = |l: Vec<ent_types::paiements_reglement::ReglementListeDto>| {
        l.into_iter().map(|x| x.id).collect::<Vec<_>>()
    };
    assert_eq!(
        ids(ent
            .reglements_a_remettre_for_actor(etab, u, r, "cheque")
            .await
            .unwrap()),
        vec![ancien, second],
        "les plus anciens d'abord"
    );
    assert_eq!(
        ids(ent
            .reglements_a_remettre_for_actor(etab, u, r, "especes")
            .await
            .unwrap()),
        vec![esp]
    );
    // Une fois remis, il n'est plus proposé ; moyen inconnu et professeur refusés.
    ent.creer_remise_for_actor(
        etab,
        u,
        r,
        &CreerRemiseBody {
            reglement_ids: vec![ancien],
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ids(ent
            .reglements_a_remettre_for_actor(etab, u, r, "cheque")
            .await
            .unwrap()),
        vec![second]
    );
    assert!(matches!(
        ent.reglements_a_remettre_for_actor(etab, u, r, "virement")
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.reglements_a_remettre_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), "cheque")
            .await,
        Err(EntDbError::Forbidden)
    ));
}
