//! Socle 25, lot P1a : caisses (PAY-158, PAY-159, PAY-161, PAY-166 ; R-P18). Migration 5500.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! * plafond des espèces (cumul du foyer, même jour) ; caisse : un libellé actif, une session ouverte à la fois ;
//! * encaissement : espèces seulement, une fois, même montant ; solde jamais négatif ; contre-passation unique ;
//! * clôture : écart motivé, second comptage au-delà de 500 €, fond de la session suivante = comptage ;
//! * droits (`facturation.gerer`), cloisonnement par établissement, gardes SQL (ajout seul, pas de suppression).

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

fn l(c: i32, q: i32) -> LigneComptage {
    LigneComptage {
        coupure_centimes: c,
        quantite: q,
    }
}

async fn reglement(
    ent: &PgEnt,
    etab: Uuid,
    u: Uuid,
    foyer: Uuid,
    moyen: &str,
    montant: i64,
) -> Result<Uuid, EntDbError> {
    ent.enregistrer_reglement_for_actor(
        etab,
        u,
        Role::Compta.as_str(),
        &ReglementBody {
            foyer_id: foyer,
            montant_centimes: montant,
            moyen: moyen.into(),
            reference: None,
            recu_le: None,
        },
    )
    .await
    .map(|r| r.id)
}

async fn caisse_ouverte(
    ent: &PgEnt,
    etab: Uuid,
    u: Uuid,
    libelle: &str,
) -> (CaisseDto, SessionDto) {
    let r = Role::Compta.as_str();
    let c = ent
        .creer_caisse_for_actor(
            etab,
            u,
            r,
            &CreerCaisseBody {
                libelle: libelle.into(),
                lieu: None,
                nature: None,
            },
        )
        .await
        .expect("caisse");
    let s = ent
        .ouvrir_caisse_for_actor(etab, u, r, c.id)
        .await
        .expect("ouverture");
    (c, s)
}

fn mvt(nature: &str, montant: Option<i64>) -> MouvementBody {
    MouvementBody {
        nature: nature.into(),
        montant_centimes: montant,
        reglement_id: None,
        recharge_id: None,
        reference: Some("BORD-1".into()),
        motif: Some("fond de caisse".into()),
    }
}

#[tokio::test]
async fn plafond_des_especes_cumule_par_foyer_et_par_jour() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u) = (c.etablissement_id, c.compta.user_id);
    let foyer = c.foyer_lea_id;
    reglement(&ent, etab, u, foyer, "especes", 60_000)
        .await
        .expect("600 €");
    let e = reglement(&ent, etab, u, foyer, "especes", 40_001)
        .await
        .expect_err("fractionnement");
    assert!(matches!(e, EntDbError::SaisieInvalide(_)), "{e:?}");
    reglement(&ent, etab, u, foyer, "especes", 40_000)
        .await
        .expect("le solde du plafond");
    reglement(&ent, etab, u, foyer, "cheque", 250_000)
        .await
        .expect("un chèque n'a pas de plafond");
    // Un autre foyer a son propre plafond.
    reglement(&ent, etab, u, c.foyer_tom_id, "especes", 100_000)
        .await
        .expect("autre foyer");
    assert!(reglement(&ent, etab, u, c.foyer_tom_id, "especes", 100_001)
        .await
        .is_err());
}

#[tokio::test]
async fn caisse_encaisse_une_fois_et_ne_sort_jamais_plus_qu_elle_ne_contient() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u) = (c.etablissement_id, c.compta.user_id);
    let r = Role::Compta.as_str();
    let (caisse, session) = caisse_ouverte(&ent, etab, u, "Accueil").await;
    assert_eq!(session.fond_ouverture_centimes, 0);
    // Libellé actif unique ; une seule session ouverte.
    assert!(ent
        .creer_caisse_for_actor(
            etab,
            u,
            r,
            &CreerCaisseBody {
                libelle: " accueil ".into(),
                lieu: None,
                nature: None
            }
        )
        .await
        .is_err());
    assert!(ent
        .ouvrir_caisse_for_actor(etab, u, r, caisse.id)
        .await
        .is_err());

    let esp = reglement(&ent, etab, u, c.foyer_lea_id, "especes", 4_500)
        .await
        .unwrap();
    let chq = reglement(&ent, etab, u, c.foyer_lea_id, "cheque", 9_000)
        .await
        .unwrap();
    let mut b = mvt("encaissement", None);
    b.reglement_id = Some(chq);
    assert!(
        ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &b)
            .await
            .is_err(),
        "un chèque n'entre pas en caisse"
    );
    b.reglement_id = Some(esp);
    b.montant_centimes = Some(4_000);
    assert!(
        ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &b)
            .await
            .is_err(),
        "montant de l'encaissement = règlement"
    );
    b.montant_centimes = None;
    let m = ent
        .mouvement_caisse_for_actor(etab, u, r, caisse.id, &b)
        .await
        .expect("encaissement");
    assert_eq!(m.montant_centimes, 4_500);
    assert!(
        ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &b)
            .await
            .is_err(),
        "une seule fois"
    );

    // Retrait au-delà du contenu refusé ; dans la limite accepté ; remise en banque avec bordereau.
    assert!(ent
        .mouvement_caisse_for_actor(etab, u, r, caisse.id, &mvt("retrait", Some(4_501)))
        .await
        .is_err());
    let rem = ent
        .mouvement_caisse_for_actor(etab, u, r, caisse.id, &mvt("remise_banque", Some(4_000)))
        .await
        .unwrap();
    assert_eq!(rem.montant_centimes, -4_000);
    let mut sans_bordereau = mvt("remise_banque", Some(10));
    sans_bordereau.reference = None;
    assert!(ent
        .mouvement_caisse_for_actor(etab, u, r, caisse.id, &sans_bordereau)
        .await
        .is_err());
    assert_eq!(
        ent.session_for_actor(etab, u, r, session.id)
            .await
            .unwrap()
            .solde_theorique_centimes,
        500
    );

    // Contre-passation : une fois, motivée, jamais d'une contre-passation ; elle ne rend pas le solde négatif.
    assert!(ent
        .contre_passer_mouvement_for_actor(
            etab,
            u,
            r,
            m.id,
            &ContrePasserBody { motif: "x".into() }
        )
        .await
        .is_err());
    let cp = ent
        .contre_passer_mouvement_for_actor(
            etab,
            u,
            r,
            rem.id,
            &ContrePasserBody {
                motif: "bordereau erroné".into(),
            },
        )
        .await
        .expect("contre-passation");
    assert_eq!(cp.montant_centimes, 4_000);
    assert!(ent
        .contre_passer_mouvement_for_actor(
            etab,
            u,
            r,
            rem.id,
            &ContrePasserBody {
                motif: "deux fois".into()
            }
        )
        .await
        .is_err());
    assert!(ent
        .contre_passer_mouvement_for_actor(
            etab,
            u,
            r,
            cp.id,
            &ContrePasserBody {
                motif: "boucle".into()
            }
        )
        .await
        .is_err());
    assert_eq!(
        ent.journal_caisse_for_actor(etab, u, r, session.id)
            .await
            .unwrap()
            .len(),
        3
    );
    // Annuler l'encaissement retirerait 45 € alors qu'il n'y en a que 45 : accepté ; une seconde sortie ne l'est plus.
    ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &mvt("retrait", Some(4_000)))
        .await
        .unwrap();
    assert!(ent
        .contre_passer_mouvement_for_actor(
            etab,
            u,
            r,
            m.id,
            &ContrePasserBody {
                motif: "erreur".into()
            }
        )
        .await
        .is_err());
}

#[tokio::test]
async fn cloture_ecart_motive_double_comptage_et_fond_suivant() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u) = (c.etablissement_id, c.compta.user_id);
    let r = Role::Compta.as_str();
    let (caisse, s) = caisse_ouverte(&ent, etab, u, "Secrétariat").await;
    ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &mvt("apport", Some(30_000)))
        .await
        .unwrap();
    // Écart sans motif refusé ; coupure inconnue refusée.
    let faux = CloturerBody {
        comptage: vec![l(5000, 5), l(100, 3)],
        second_comptage: None,
        motif_ecart: None,
    };
    assert!(matches!(
        ent.cloturer_session_for_actor(etab, u, r, s.id, &faux)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let inconnue = CloturerBody {
        comptage: vec![l(300, 1)],
        second_comptage: None,
        motif_ecart: None,
    };
    assert!(ent
        .cloturer_session_for_actor(etab, u, r, s.id, &inconnue)
        .await
        .is_err());
    // Au-delà de 500 € : second comptage exigé et identique.
    ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &mvt("apport", Some(40_000)))
        .await
        .unwrap();
    let juste = vec![l(10_000, 7)];
    let sans = CloturerBody {
        comptage: juste.clone(),
        second_comptage: None,
        motif_ecart: None,
    };
    assert!(ent
        .cloturer_session_for_actor(etab, u, r, s.id, &sans)
        .await
        .is_err());
    let diff = CloturerBody {
        comptage: juste.clone(),
        second_comptage: Some(vec![l(10_000, 6)]),
        motif_ecart: None,
    };
    assert!(matches!(
        ent.cloturer_session_for_actor(etab, u, r, s.id, &diff)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Comptage 690 € pour 700 € théoriques : motif exigé.
    let ecart = vec![l(10_000, 6), l(5000, 1), l(2000, 2)];
    let a = CloturerBody {
        comptage: ecart.clone(),
        second_comptage: Some(ecart.clone()),
        motif_ecart: None,
    };
    assert!(ent
        .cloturer_session_for_actor(etab, u, r, s.id, &a)
        .await
        .is_err());
    let a = CloturerBody {
        comptage: ecart.clone(),
        second_comptage: Some(ecart),
        motif_ecart: Some("billet de 10 € rendu en trop".into()),
    };
    let close = ent
        .cloturer_session_for_actor(etab, u, r, s.id, &a)
        .await
        .expect("clôture");
    assert_eq!(
        (
            close.statut.as_str(),
            close.compte_centimes,
            close.ecart_centimes,
            close.double_comptage
        ),
        ("close", Some(69_000), Some(-1_000), Some(true))
    );
    assert_eq!(close.solde_theorique_centimes, 70_000);
    // Plus de mouvement ni de seconde clôture ; la session suivante part du comptage.
    assert!(ent
        .mouvement_caisse_for_actor(etab, u, r, caisse.id, &mvt("apport", Some(100)))
        .await
        .is_err());
    assert!(ent
        .cloturer_session_for_actor(etab, u, r, s.id, &a)
        .await
        .is_err());
    let s2 = ent
        .ouvrir_caisse_for_actor(etab, u, r, caisse.id)
        .await
        .unwrap();
    assert_eq!(s2.fond_ouverture_centimes, 69_000);
    // Archivage : refusé tant qu'une session est ouverte.
    assert!(ent
        .archiver_caisse_for_actor(etab, u, r, caisse.id)
        .await
        .is_err());
    ent.cloturer_session_for_actor(
        etab,
        u,
        r,
        s2.id,
        &CloturerBody {
            comptage: vec![l(10_000, 6), l(5000, 1), l(2000, 2)],
            second_comptage: Some(vec![l(10_000, 6), l(5000, 1), l(2000, 2)]),
            motif_ecart: None,
        },
    )
    .await
    .unwrap();
    ent.archiver_caisse_for_actor(etab, u, r, caisse.id)
        .await
        .expect("archivage");
    assert!(ent
        .ouvrir_caisse_for_actor(etab, u, r, caisse.id)
        .await
        .is_err());
}

#[tokio::test]
async fn droits_cloisonnement_et_gardes_sql() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u) = (c.etablissement_id, c.compta.user_id);
    let r = Role::Compta.as_str();
    let (caisse, s) = caisse_ouverte(&ent, etab, u, "Voyage").await;
    let m = ent
        .mouvement_caisse_for_actor(etab, u, r, caisse.id, &mvt("apport", Some(1_000)))
        .await
        .unwrap();
    // Un professeur et un parent n'ont aucun accès.
    for (user, role) in [
        (c.prof.user_id, Role::Prof.as_str()),
        (c.parent_lea.user_id, Role::Parent.as_str()),
    ] {
        assert!(matches!(
            ent.caisses_for_actor(etab, user, role).await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.ouvrir_caisse_for_actor(etab, user, role, caisse.id)
                .await,
            Err(EntDbError::Forbidden)
        ));
    }
    // Un autre établissement ne voit ni la caisse, ni la session, ni le mouvement.
    let (_, autre) = labo().await.unwrap();
    let (e2, u2) = (autre.etablissement_id, autre.compta.user_id);
    assert_ne!(e2, etab);
    assert!(ent.session_for_actor(e2, u2, r, s.id).await.is_err());
    assert!(ent
        .ouvrir_caisse_for_actor(e2, u2, r, caisse.id)
        .await
        .is_err());
    assert!(ent
        .contre_passer_mouvement_for_actor(
            e2,
            u2,
            r,
            m.id,
            &ContrePasserBody {
                motif: "intrusion".into()
            }
        )
        .await
        .is_err());
    assert!(ent
        .caisses_for_actor(e2, u2, r)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != caisse.id));
    // Gardes SQL : ajout seul, pas de suppression, pas de réécriture de la session ni de la caisse.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_fin_caisse_mouvement SET motif = 'autre motif' WHERE id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_caisse_mouvement WHERE id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_caisse_session WHERE id = $1")
            .bind(s.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_fin_caisse_session SET fond_ouverture_centimes = 5 WHERE id = $1"
    )
    .bind(s.id)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query("DELETE FROM ent_fin_caisse WHERE id = $1")
        .bind(caisse.id)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_fin_caisse SET libelle = 'Renommée' WHERE id = $1")
            .bind(caisse.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Un événement n'emporte aucun montant.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'paiements.%' AND payload::text ~* 'centimes|montant'",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn gardes_sql_comptage_et_encaissement() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u) = (c.etablissement_id, c.compta.user_id);
    let r = Role::Compta.as_str();
    let (caisse, s) = caisse_ouverte(&ent, etab, u, "Garde").await;
    let chq = reglement(&ent, etab, u, c.foyer_lea_id, "cheque", 1_000)
        .await
        .unwrap();
    let pool = ent.pool_verif();
    // Un chèque n'entre pas en caisse, même par SQL direct.
    assert!(sqlx::query(
        "INSERT INTO ent_fin_caisse_mouvement (id, etablissement_id, session_id, nature, montant_centimes, reglement_id, cree_par)
         VALUES ($1, $2, $3, 'encaissement', 1000, $4, $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(s.id).bind(chq).bind(u).execute(pool).await.is_err());
    // Après clôture, plus aucun comptage ne s'insère.
    ent.cloturer_session_for_actor(
        etab,
        u,
        r,
        s.id,
        &CloturerBody {
            comptage: vec![],
            second_comptage: None,
            motif_ecart: None,
        },
    )
    .await
    .unwrap();
    assert!(sqlx::query(
        "INSERT INTO ent_fin_caisse_comptage (id, etablissement_id, session_id, comptage, coupure_centimes, quantite)
         VALUES ($1, $2, $3, 1, 500, 1)")
        .bind(Uuid::new_v4()).bind(etab).bind(s.id).execute(pool).await.is_err());
    let _ = caisse;
}
