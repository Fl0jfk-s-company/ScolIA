//! Socle 13, lot D13 : sanctions prononcées hors ScolIA, éprouvées contre PostgreSQL (labo).
//!
//! La direction seule enregistre une sanction prononcée hors ScolIA ; la compétence, la durée et l'échéance
//! d'effacement sont contrôlées ; aucun courrier ne part. La reprise de l'ancienne génération est retirée avec ses
//! tables (lot D14). Chaque test travaille dans un **établissement supplémentaire**.

use super::*;
use crate::discipline_d13::EnregistrerSanction;
use chrono::{Duration, NaiveDate};
use ent_discipline::{AutoriteExterne, CategorieSanction, Sursis};
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_brain_p0();
    })
    .await;
    Some(ent)
}

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(_, _)))
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Forbidden) | Err(EntDbError::Refus(RefusMetier::Interdit, _))
    )
}

async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

fn enregistrer(
    eleve: Uuid,
    categorie: CategorieSanction,
    autorite: AutoriteExterne,
    decision_le: NaiveDate,
) -> EnregistrerSanction {
    EnregistrerSanction {
        eleve_id: eleve,
        categorie,
        autorite,
        decision_le,
        service: None,
        duree_jours: None,
        debut: None,
        heures: None,
        sursis: Sursis::Aucun,
        sursis_jours: None,
    }
}

#[tokio::test]
async fn d13_sanction_prononcee_hors_scolia() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let admin = (cast.admin.user_id, "admin");
    let cpe = (cast.cpe.user_id, "cpe");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let blame = enregistrer(
        lea,
        CategorieSanction::Blame,
        AutoriteExterne::Chef,
        jour - Duration::days(60),
    );

    assert!(interdit(
        ent.discipline_enregistrer_sanction_for_actor(etab, cpe.0, cpe.1, blame.clone())
            .await
    ));
    assert!(
        ent.discipline_enregistrer_sanction_for_actor(etab, admin.0, admin.1, blame.clone())
            .await
            .is_err(),
        "profil direction"
    );
    assert!(
        refuse(
            ent.discipline_enregistrer_sanction_for_actor(
                etab,
                dir.0,
                dir.1,
                enregistrer(
                    lea,
                    CategorieSanction::Avertissement,
                    AutoriteExterne::Chef,
                    jour - Duration::days(400)
                )
            )
            .await
        ),
        "déjà effacée"
    );
    assert!(
        refuse(
            ent.discipline_enregistrer_sanction_for_actor(
                etab,
                dir.0,
                dir.1,
                enregistrer(
                    lea,
                    CategorieSanction::Blame,
                    AutoriteExterne::Chef,
                    jour + Duration::days(1)
                )
            )
            .await
        ),
        "jamais future"
    );
    assert!(
        refuse(
            ent.discipline_enregistrer_sanction_for_actor(
                etab,
                dir.0,
                dir.1,
                enregistrer(
                    lea,
                    CategorieSanction::ExclusionDefinitive,
                    AutoriteExterne::Chef,
                    jour - Duration::days(5)
                )
            )
            .await
        ),
        "le chef seul ne prononce pas l'exclusion définitive"
    );

    let s = ent
        .discipline_enregistrer_sanction_for_actor(etab, dir.0, dir.1, blame)
        .await
        .expect("blâme");
    assert!(s.numero.starts_with("SAN-") && s.efface_prevu_le.is_some_and(|e| e > jour));
    let (instance, autorite, motivation, etat): (String, Option<String>, Option<String>, String) = sqlx::query_as(
        "SELECT prononcee_par_instance, autorite_externe, motivation, etat FROM ent_dis_sanction WHERE id = $1")
        .bind(s.sanction_id).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(
        (
            instance.as_str(),
            autorite.as_deref(),
            motivation,
            etat.as_str()
        ),
        ("hors_scolia", Some("chef"), None, "notifiee")
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_procedure WHERE id = $1 AND instance = 'hors_scolia'
                              AND etat = 'notifiee'",
            s.procedure_id
        )
        .await,
        1
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_piece_emise WHERE procedure_id = $1",
            s.procedure_id
        )
        .await,
        0,
        "aucun courrier"
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1
                              AND type = 'discipline.sanction_enregistree'",
            s.sanction_id
        )
        .await,
        1
    );
    assert!(
        sqlx::query("UPDATE ent_dis_sanction SET autorite_externe = 'conseil' WHERE id = $1")
            .bind(s.sanction_id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "autorité figée"
    );

    // Le conseil prononce l'exclusion définitive (effacée au terme de la scolarité) ; une exclusion temporaire a sa
    // durée et son début.
    let d = ent
        .discipline_enregistrer_sanction_for_actor(
            etab,
            dir.0,
            dir.1,
            enregistrer(
                lea,
                CategorieSanction::ExclusionDefinitive,
                AutoriteExterne::Conseil,
                jour - Duration::days(5),
            ),
        )
        .await
        .unwrap();
    assert_eq!(d.efface_prevu_le, None);
    let mut excl = enregistrer(
        lea,
        CategorieSanction::ExclusionEtablissement,
        AutoriteExterne::Chef,
        jour - Duration::days(10),
    );
    assert!(
        refuse(
            ent.discipline_enregistrer_sanction_for_actor(etab, dir.0, dir.1, excl.clone())
                .await
        ),
        "durée"
    );
    excl.duree_jours = Some(2);
    excl.debut = Some(jour - Duration::days(10));
    let e = ent
        .discipline_enregistrer_sanction_for_actor(etab, dir.0, dir.1, excl)
        .await
        .unwrap();
    let fin: Option<NaiveDate> =
        sqlx::query_scalar("SELECT fin FROM ent_dis_sanction WHERE id = $1")
            .bind(e.sanction_id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(fin.is_some_and(|f| f >= jour - Duration::days(10)));
}
