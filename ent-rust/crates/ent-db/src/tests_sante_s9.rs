//! Socle 34 santé, lot S9 : conservation, destruction confirmée, gel, journal des destructions et dossier de liaison,
//! éprouvés contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignorés.

use super::tests_sante_s3::{cercle, evenements, interdit, labo, refus, INF};
use crate::sante_s9::{Detruire, FixerDuree, LigneADetruire, PoserGel, PreparerLiaison};
use chrono::Duration;
use uuid::Uuid;

async fn consigne(
    pool: &sqlx::PgPool,
    etab: Uuid,
    eleve: Uuid,
    par: Uuid,
    code: &str,
    du: chrono::NaiveDate,
    au: chrono::NaiveDate,
) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_san_consigne (id, etablissement_id, eleve_id, code, source, motif_manuelle, du, au, publie_par)
                 VALUES ($1, $2, $3, $7, 'manuelle', 'mesure_temporaire', $4, $5, $6)")
        .bind(id).bind(etab).bind(eleve).bind(du).bind(au).bind(par).bind(code).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_san_consigne_audience (etablissement_id, consigne_id, audience) VALUES ($1, $2, 'professeurs')")
        .bind(etab).bind(id).execute(pool).await.unwrap();
    id
}

async fn compte(pool: &sqlx::PgPool, table: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE id = $1"))
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn s9_echus_gel_destruction_confirmee_et_journal() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (inf, _) = cercle(&ent, &cast).await;
    let (dir, prof, parent) = (
        cast.direction.user_id,
        cast.profs[0].user_id,
        cast.eleves[0].parent.user_id,
    );
    let pool = ent.pool_verif();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let eleve = cast.eleves[2].id;

    // Une consigne et un passage anciens, une consigne encore valable.
    let vieille = consigne(
        pool,
        etab,
        eleve,
        inf,
        "eviter_chaleur",
        jour - Duration::days(900),
        jour - Duration::days(850),
    )
    .await;
    let recente = consigne(
        pool,
        etab,
        eleve,
        inf,
        "eviter_latex",
        jour,
        jour + Duration::days(30),
    )
    .await;
    let passage = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_san_mouvement (id, etablissement_id, eleve_id, origine, arrivee_le, arrivee_saisie_le,
                     arrivee_par, issue, issue_le, issue_saisie_le, issue_par)
                 VALUES ($1, $2, $3, 'venu_seul', now() - interval '1200 days', now() - interval '1200 days', $4,
                     'retour_classe', now() - interval '1200 days', now() - interval '1200 days', $4)")
        .bind(passage).bind(etab).bind(eleve).bind(inf).execute(pool).await.unwrap();

    // Droits : la revue est à l'infirmerie du cercle ; les durées à la direction (ou au DPO).
    assert!(interdit(
        ent.sante_conservation_echus_for_actor(etab, prof, "prof")
            .await
    ));
    assert!(interdit(
        ent.sante_conservation_echus_for_actor(etab, parent, "parent")
            .await
    ));
    assert!(interdit(
        ent.sante_conservation_echus_for_actor(etab, dir, "direction")
            .await
    ));
    assert!(interdit(
        ent.sante_conservation_fixer_for_actor(
            etab,
            inf,
            INF,
            FixerDuree {
                categorie: "consignes".into(),
                mois: Some(12)
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_conservation_fixer_for_actor(
            etab,
            dir,
            "direction",
            FixerDuree {
                categorie: "inconnue".into(),
                mois: Some(1)
            }
        )
        .await
    ));
    let d = ent
        .sante_conservation_fixer_for_actor(
            etab,
            dir,
            "direction",
            FixerDuree {
                categorie: "consignes".into(),
                mois: Some(12),
            },
        )
        .await
        .unwrap();
    assert!(
        d.iter()
            .any(|x| x.categorie == "crises" && x.mois.is_none()),
        "sans durée dans la conception : rien"
    );

    // Purge éteinte : une durée non enregistrée ne propose rien, même pour des données anciennes.
    let e = ent
        .sante_conservation_echus_for_actor(etab, inf, INF)
        .await
        .unwrap();
    assert!(
        e.lignes.iter().all(|l| l.categorie == "consignes"),
        "les passages n'ont pas de durée enregistrée"
    );
    ent.sante_conservation_fixer_for_actor(
        etab,
        dir,
        "direction",
        FixerDuree {
            categorie: "mouvements".into(),
            mois: Some(12),
        },
    )
    .await
    .unwrap();

    // Le journal seul n'ouvre rien : la ligne doit être désignée, dans la même transaction, pour le même élève.
    let journal = "INSERT INTO ent_san_destruction (id, etablissement_id, lot_id, categorie, eleve_id, nb_lignes,
                       reference_max, duree_mois, confirme_par) VALUES ($1, $2, $1, $3, $4, 1, ent_aujourdhui(), 12, $5)";
    let cible = "INSERT INTO ent_san_destruction_cible (destruction_id, etablissement_id, cible_id) VALUES ($1, $2, $3)";
    let suppr = "DELETE FROM ent_san_consigne WHERE id = $1";
    let essai = |categorie: &'static str, sur: Uuid, designee: Option<Uuid>| async move {
        let mut tx = pool.begin().await.unwrap();
        let d = Uuid::new_v4();
        sqlx::query(journal)
            .bind(d)
            .bind(etab)
            .bind(categorie)
            .bind(sur)
            .bind(inf)
            .execute(&mut *tx)
            .await
            .unwrap();
        if let Some(c) = designee {
            sqlx::query(cible)
                .bind(d)
                .bind(etab)
                .bind(c)
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        let r = sqlx::query(suppr).bind(vieille).execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        r.is_ok()
    };
    assert!(!essai("consignes", eleve, None).await, "journal sans cible");
    assert!(
        !essai("consignes", eleve, Some(recente)).await,
        "une autre ligne désignée"
    );
    assert!(
        !essai("pai", eleve, Some(vieille)).await,
        "une autre catégorie"
    );
    assert!(
        !essai("consignes", cast.eleves[1].id, Some(vieille)).await,
        "un autre élève"
    );
    // Un journal validé ne rouvre rien dans la transaction suivante, et n'accepte plus de cible.
    let ancien = Uuid::new_v4();
    sqlx::query(journal)
        .bind(ancien)
        .bind(etab)
        .bind("consignes")
        .bind(eleve)
        .bind(inf)
        .execute(pool)
        .await
        .unwrap();
    assert!(sqlx::query(cible)
        .bind(ancien)
        .bind(etab)
        .bind(vieille)
        .execute(pool)
        .await
        .is_err());
    // Dossier gelé : la base refuse le journal de l'élève, et la cible même inscrite sous un autre élève.
    let g = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_san_gel (id, etablissement_id, eleve_id, motif, pose_par) VALUES ($1, $2, $3, 'contentieux', $4)")
        .bind(g).bind(etab).bind(eleve).bind(inf).execute(pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    let d = Uuid::new_v4();
    sqlx::query(journal)
        .bind(d)
        .bind(etab)
        .bind("consignes")
        .bind(cast.eleves[1].id)
        .bind(inf)
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(sqlx::query(cible)
        .bind(d)
        .bind(etab)
        .bind(vieille)
        .execute(&mut *tx)
        .await
        .is_err());
    tx.rollback().await.unwrap();
    sqlx::query("UPDATE ent_san_gel SET leve_le = now(), leve_par = $2 WHERE id = $1")
        .bind(g)
        .bind(inf)
        .execute(pool)
        .await
        .unwrap();

    // Hors destruction, la base refuse toujours toute suppression.
    assert!(sqlx::query("DELETE FROM ent_san_consigne WHERE id = $1")
        .bind(vieille)
        .execute(pool)
        .await
        .is_err());
    assert!(sqlx::query("DELETE FROM ent_san_mouvement WHERE id = $1")
        .bind(passage)
        .execute(pool)
        .await
        .is_err());

    let lignes = |e: &crate::sante_s9::Echus| -> Vec<LigneADetruire> {
        e.lignes
            .iter()
            .filter(|l| {
                l.eleve_id == Some(eleve) && ["consignes", "mouvements"].contains(&l.categorie)
            })
            .map(|l| LigneADetruire {
                categorie: l.categorie.into(),
                eleve_id: l.eleve_id,
                nb: l.nb,
            })
            .collect()
    };
    let e = ent
        .sante_conservation_echus_for_actor(etab, inf, INF)
        .await
        .unwrap();
    let revue = lignes(&e);
    assert_eq!(revue.len(), 2, "consigne et passage anciens");

    // Gel : plus rien n'est proposé ni détruit.
    let gels = ent
        .sante_gel_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserGel {
                eleve_id: eleve,
                motif: "contentieux".into(),
            },
        )
        .await
        .unwrap();
    let gel = gels.iter().find(|g| g.eleve_id == eleve).unwrap().id;
    assert!(lignes(
        &ent.sante_conservation_echus_for_actor(etab, inf, INF)
            .await
            .unwrap()
    )
    .is_empty());
    assert!(refus(
        ent.sante_conservation_detruire_for_actor(
            etab,
            inf,
            INF,
            Detruire {
                confirmation: "DETRUIRE".into(),
                lignes: revue.clone()
            }
        )
        .await
    ));
    ent.sante_gel_lever_for_actor(etab, inf, INF, gel)
        .await
        .unwrap();

    // Confirmation explicite et liste inchangée.
    assert!(refus(
        ent.sante_conservation_detruire_for_actor(
            etab,
            inf,
            INF,
            Detruire {
                confirmation: "oui".into(),
                lignes: revue.clone()
            }
        )
        .await
    ));
    let mut faussee = revue.clone();
    faussee[0].nb += 1;
    assert!(refus(
        ent.sante_conservation_detruire_for_actor(
            etab,
            inf,
            INF,
            Detruire {
                confirmation: "DETRUIRE".into(),
                lignes: faussee
            }
        )
        .await
    ));
    assert!(interdit(
        ent.sante_conservation_detruire_for_actor(
            etab,
            dir,
            "direction",
            Detruire {
                confirmation: "DETRUIRE".into(),
                lignes: revue.clone()
            }
        )
        .await
    ));
    assert_eq!(
        compte(pool, "ent_san_consigne", vieille).await,
        1,
        "tout ou rien"
    );

    let r = ent
        .sante_conservation_detruire_for_actor(
            etab,
            inf,
            INF,
            Detruire {
                confirmation: "DETRUIRE".into(),
                lignes: revue.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(r.lignes, 2);
    assert_eq!(compte(pool, "ent_san_consigne", vieille).await, 0);
    assert_eq!(compte(pool, "ent_san_mouvement", passage).await, 0);
    assert_eq!(compte(pool, "ent_san_consigne", recente).await, 1);
    // L'autorisation ne survit pas à la transaction.
    assert!(sqlx::query("DELETE FROM ent_san_consigne WHERE id = $1")
        .bind(recente)
        .execute(pool)
        .await
        .is_err());
    assert!(evenements(&ent, etab, "sante.donnees_detruites").await >= 1);

    // Journal : ajout seul, lu du cercle et du DPO, jamais d'un professeur.
    let j = ent
        .sante_destructions_for_actor(etab, inf, INF)
        .await
        .unwrap();
    assert_eq!(j.iter().filter(|x| x.lot_id == r.lot_id).count(), 2);
    assert!(interdit(
        ent.sante_destructions_for_actor(etab, prof, "prof").await
    ));
    assert!(
        sqlx::query("DELETE FROM ent_san_destruction WHERE lot_id = $1")
            .bind(r.lot_id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_san_destruction SET nb_lignes = 9 WHERE lot_id = $1")
            .bind(r.lot_id)
            .execute(pool)
            .await
            .is_err()
    );
    // Rejouer la même revue : il n'y a plus rien.
    assert!(refus(
        ent.sante_conservation_detruire_for_actor(
            etab,
            inf,
            INF,
            Detruire {
                confirmation: "DETRUIRE".into(),
                lignes: revue
            }
        )
        .await
    ));
}

#[tokio::test]
async fn s9_dossier_de_liaison_avec_accord() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (inf, _) = cercle(&ent, &cast).await;
    let prof = cast.profs[0].user_id;
    let pool = ent.pool_verif();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let eleve = cast.eleves[0].id;
    consigne(
        pool,
        etab,
        eleve,
        inf,
        "ascenseur",
        jour,
        jour + Duration::days(30),
    )
    .await;

    assert!(interdit(
        ent.sante_liaison_accords_for_actor(etab, prof, "prof", eleve)
            .await
    ));
    let a = ent
        .sante_liaison_accords_for_actor(etab, inf, INF, eleve)
        .await
        .unwrap();
    assert!(!a.majeur);
    let titulaire = a.titulaires.first().expect("un titulaire").personne_id;
    let p = |accord: &str, personne: Option<Uuid>| PreparerLiaison {
        accord_de: accord.into(),
        personne_id: personne,
        accord_le: None,
        destinataire: "famille".into(),
    };
    assert!(refus(
        ent.sante_liaison_preparer_for_actor(etab, inf, INF, eleve, p("eleve_majeur", None))
            .await
    ));
    assert!(refus(
        ent.sante_liaison_preparer_for_actor(
            etab,
            inf,
            INF,
            eleve,
            p("titulaire", Some(Uuid::new_v4()))
        )
        .await
    ));
    assert!(interdit(
        ent.sante_liaison_preparer_for_actor(
            etab,
            prof,
            "prof",
            eleve,
            p("titulaire", Some(titulaire))
        )
        .await
    ));
    let d = ent
        .sante_liaison_preparer_for_actor(etab, inf, INF, eleve, p("titulaire", Some(titulaire)))
        .await
        .unwrap();
    assert!(!d.consignes.is_empty() && d.consignes.iter().all(|c| !c.libelle.is_empty()));
    assert!(
        sqlx::query("DELETE FROM ent_san_liaison WHERE eleve_id = $1")
            .bind(eleve)
            .execute(pool)
            .await
            .is_err()
    );
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND eleve_id = $2
                                     AND categorie = 'liaison'",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(n >= 2);
}
