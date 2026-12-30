//! Socle 33, lot VI1 : garde-fous SQL de la migration 2660 (salles, sessions, participations, journal),
//! contre la base locale (feature `labo`) ; sans `ENT_DATABASE_URL`, ignorés en local.
//!
//! | Règle | Test |
//! |---|---|
//! | R-VI1 une salle naît d'un contexte, une seule par contexte | `contexte_ferme_et_unique` |
//! | R-VI17 chat conservé ⇒ chat ouvert ; R-VI22 enregistrement hors séance et réunion | `chat_et_enregistrement` |
//! | Une session ouverte à la fois, une participation = une personne ou un invité | `sessions_et_participations` |
//! | Journal en ajout seul, clés composites entre établissements | `journal_et_cloisonnement` |

use super::*;
use crate::tests_agenda_ag0::labo;
use uuid::Uuid;

async fn essai(ent: &PgEnt, etab: Uuid, sql: &str, binds: &[Uuid]) -> Result<(), sqlx::Error> {
    let mut tx = ent.pool_verif().begin().await?;
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await?;
    let mut q = sqlx::query(sql);
    for b in binds {
        q = q.bind(*b);
    }
    q.execute(&mut *tx).await?;
    tx.commit().await
}

const SALLE: &str =
    "INSERT INTO ent_visio_salle (id, etablissement_id, contexte, contexte_id, salle_attente) \
                     VALUES ($1, $2, 'seance', $3, false)";

#[tokio::test]
async fn contexte_ferme_et_unique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let ctx = Uuid::new_v4();
    essai(&ent, etab, SALLE, &[Uuid::new_v4(), etab, ctx])
        .await
        .unwrap();
    // Même contexte : refusé (R-VI1, une salle par contexte).
    assert!(essai(&ent, etab, SALLE, &[Uuid::new_v4(), etab, ctx])
        .await
        .is_err());
    // Contexte hors vocabulaire : refusé.
    let sql =
        "INSERT INTO ent_visio_salle (id, etablissement_id, contexte, contexte_id, salle_attente) \
               VALUES ($1, $2, 'lien_public', $3, false)";
    assert!(
        essai(&ent, etab, sql, &[Uuid::new_v4(), etab, Uuid::new_v4()])
            .await
            .is_err()
    );
}

#[tokio::test]
async fn chat_et_enregistrement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let ins = |ctx: &str, extra: &str| {
        format!(
            "INSERT INTO ent_visio_salle (id, etablissement_id, contexte, contexte_id, salle_attente{extra}) \
             VALUES ($1, $2, '{ctx}', $3, false{})",
            if extra.is_empty() { "" } else { ", true" }
        )
    };
    // Enregistrement permis : séance oui, rendez-vous et conseil non (R-VI22).
    essai(
        &ent,
        etab,
        &ins("seance", ", enregistrement_permis"),
        &[Uuid::new_v4(), etab, Uuid::new_v4()],
    )
    .await
    .unwrap();
    for ctx in ["rdv", "conseil", "permanence", "fil"] {
        assert!(
            essai(
                &ent,
                etab,
                &ins(ctx, ", enregistrement_permis"),
                &[Uuid::new_v4(), etab, Uuid::new_v4()]
            )
            .await
            .is_err(),
            "{ctx}"
        );
    }
    // Chat conservé sans chat ouvert : refusé (R-VI17).
    assert!(essai(
        &ent,
        etab,
        &ins("reunion", ", chat_conserve"),
        &[Uuid::new_v4(), etab, Uuid::new_v4()]
    )
    .await
    .is_err());
}

#[tokio::test]
async fn sessions_et_participations() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (salle, s1, s2) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    essai(&ent, etab, SALLE, &[salle, etab, Uuid::new_v4()])
        .await
        .unwrap();
    let ouvre = "INSERT INTO ent_visio_session (id, etablissement_id, salle_id, debut_prevu, fin_prevue, ouverte_le, hote_personne_id) \
                 VALUES ($1, $2, $3, now(), now() + interval '1 hour', now(), $4)";
    essai(&ent, etab, ouvre, &[s1, etab, salle, Uuid::new_v4()])
        .await
        .unwrap();
    // Une seule session ouverte par salle.
    assert!(essai(&ent, etab, ouvre, &[s2, etab, salle, Uuid::new_v4()])
        .await
        .is_err());
    // Horaire inversé : refusé.
    let inverse = "INSERT INTO ent_visio_session (id, etablissement_id, salle_id, debut_prevu, fin_prevue, hote_personne_id) \
                   VALUES ($1, $2, $3, now(), now() - interval '1 hour', $4)";
    assert!(essai(
        &ent,
        etab,
        inverse,
        &[Uuid::new_v4(), etab, salle, Uuid::new_v4()]
    )
    .await
    .is_err());
    // Participation : une personne XOR un invité.
    let part = "INSERT INTO ent_visio_participation (etablissement_id, session_id, personne_id, role, entree_le) \
                VALUES ($1, $2, $3, 'participant', now())";
    essai(&ent, etab, part, &[etab, s1, Uuid::new_v4()])
        .await
        .unwrap();
    let ni_l_un_ni_l_autre =
        "INSERT INTO ent_visio_participation (etablissement_id, session_id, role, entree_le) \
                              VALUES ($1, $2, 'participant', now())";
    assert!(essai(&ent, etab, ni_l_un_ni_l_autre, &[etab, s1])
        .await
        .is_err());
    // Un invité ne reçoit que intervenant ou observateur.
    let invite = "INSERT INTO ent_visio_invite (etablissement_id, salle_id, nom_affiche, adresse_empreinte, empreinte_jeton, role, expire_le, invite_par) \
                  VALUES ($1, $2, 'Interprète', 'h1:a', 'h1:b', 'hote', now() + interval '1 day', $3)";
    assert!(essai(&ent, etab, invite, &[etab, salle, Uuid::new_v4()])
        .await
        .is_err());
}

#[tokio::test]
async fn journal_et_cloisonnement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let id = Uuid::new_v4();
    let ajout = "INSERT INTO ent_visio_journal (id, etablissement_id, action_code) VALUES ($1, $2, 'salle_creee')";
    essai(&ent, etab, ajout, &[id, etab]).await.unwrap();
    assert!(essai(
        &ent,
        etab,
        "INSERT INTO ent_visio_journal (id, etablissement_id, action_code) VALUES ($1, $2, 'ecoute_discrete')",
        &[Uuid::new_v4(), etab]
    )
    .await
    .is_err());
    assert!(essai(
        &ent,
        etab,
        "UPDATE ent_visio_journal SET action_code = 'sortie' WHERE id = $1",
        &[id]
    )
    .await
    .is_err());
    assert!(essai(
        &ent,
        etab,
        "DELETE FROM ent_visio_journal WHERE id = $1",
        &[id]
    )
    .await
    .is_err());
    // Une session ne peut pas désigner la salle d'un autre établissement (clé composite).
    let (salle, autre) = (Uuid::new_v4(), Uuid::new_v4());
    essai(&ent, etab, SALLE, &[salle, etab, Uuid::new_v4()])
        .await
        .unwrap();
    let sess = "INSERT INTO ent_visio_session (etablissement_id, salle_id, debut_prevu, fin_prevue, hote_personne_id) \
                VALUES ($1, $2, now(), now() + interval '1 hour', $3)";
    assert!(essai(&ent, autre, sess, &[autre, salle, Uuid::new_v4()])
        .await
        .is_err());
}

// ---- Lot VI1b : dépôt des salles et des sessions (`visio_vi1.rs`) -------------------------------------------------

mod depot {
    use super::*;
    use chrono::{DateTime, Duration, TimeZone, Utc};
    use ent_visio::vocab::CauseFermeture;
    use ent_visio::{Contexte, RoleSalle};

    fn t(h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2027, 2, 3, h, m, 0).unwrap()
    }

    #[tokio::test]
    async fn salle_idempotente_et_cadre_du_contexte() {
        let Some((ent, cast)) = labo().await else {
            return;
        };
        let etab = cast.etablissement_id;
        let ctx = Uuid::new_v4();
        let a = ent
            .visio_salle_pour_a(etab, Contexte::Rdv, ctx, None, t(8, 0))
            .await
            .unwrap();
        let b = ent
            .visio_salle_pour_a(etab, Contexte::Rdv, ctx, None, t(8, 5))
            .await
            .unwrap();
        assert_eq!(a, b, "même contexte, même salle");
        // Le cadre d'un rendez-vous : salle d'attente et chiffrement de bout en bout (§8.2).
        assert!(a.salle_attente && a.e2ee && a.etat == "prete");
        let s = ent
            .visio_salle_pour_a(etab, Contexte::Seance, Uuid::new_v4(), None, t(8, 0))
            .await
            .unwrap();
        assert!(!s.salle_attente && !s.e2ee && s.chat_ouvert);
        assert_ne!(a.cle_media, s.cle_media);
    }

    #[tokio::test]
    async fn session_entrees_exclusion_fermeture() {
        let Some((ent, cast)) = labo().await else {
            return;
        };
        let etab = cast.etablissement_id;
        let hote = Uuid::new_v4();
        let eleve = Uuid::new_v4();
        let salle = ent
            .visio_salle_pour_a(etab, Contexte::Seance, Uuid::new_v4(), Some(hote), t(8, 0))
            .await
            .unwrap();
        let (d, f) = (t(9, 0), t(10, 0));
        // Fin avant le début : refusée.
        assert!(ent
            .visio_ouvrir_session_a(etab, salle.id, hote, f, d, t(8, 55))
            .await
            .is_err());
        let s = ent
            .visio_ouvrir_session_a(etab, salle.id, hote, d, f, t(8, 55))
            .await
            .unwrap();
        // Une seule session ouverte par salle.
        assert!(matches!(
            ent.visio_ouvrir_session_a(etab, salle.id, hote, d, f, t(8, 56))
                .await,
            Err(EntDbError::Refus(RefusMetier::Conflit, _))
        ));
        ent.visio_entrer_a(etab, s, hote, RoleSalle::Hote, None, t(8, 56))
            .await
            .unwrap();
        ent.visio_entrer_a(etab, s, eleve, RoleSalle::Participant, Some(hote), t(9, 1))
            .await
            .unwrap();
        // Déjà dedans : conflit ; sortie puis retour : permis.
        assert!(matches!(
            ent.visio_entrer_a(etab, s, eleve, RoleSalle::Participant, None, t(9, 2))
                .await,
            Err(EntDbError::Refus(RefusMetier::Conflit, _))
        ));
        ent.visio_sortir_a(etab, s, eleve, t(9, 10)).await.unwrap();
        ent.visio_entrer_a(etab, s, eleve, RoleSalle::Participant, None, t(9, 12))
            .await
            .unwrap();
        // Exclusion : motif inconnu refusé ; puis plus de retour (R-VI3).
        assert!(ent
            .visio_exclure_a(etab, s, eleve, hote, "ennui", t(9, 20))
            .await
            .is_err());
        ent.visio_exclure_a(etab, s, eleve, hote, "comportement", t(9, 20))
            .await
            .unwrap();
        assert!(matches!(
            ent.visio_entrer_a(etab, s, eleve, RoleSalle::Participant, None, t(9, 25))
                .await,
            Err(EntDbError::Refus(RefusMetier::Conflit, _))
        ));
        // Fermeture : une fois ; la salle redevient prête et une nouvelle session peut s'ouvrir.
        ent.visio_fermer_session_a(etab, s, CauseFermeture::Hote, Some(hote), t(9, 50))
            .await
            .unwrap();
        assert!(matches!(
            ent.visio_fermer_session_a(etab, s, CauseFermeture::Hote, Some(hote), t(9, 51))
                .await,
            Err(EntDbError::Refus(RefusMetier::Conflit, _))
        ));
        assert!(matches!(
            ent.visio_entrer_a(etab, s, hote, RoleSalle::Hote, None, t(9, 52))
                .await,
            Err(EntDbError::Refus(RefusMetier::Conflit, _))
        ));
        ent.visio_ouvrir_session_a(
            etab,
            salle.id,
            hote,
            d + Duration::days(1),
            f + Duration::days(1),
            t(9, 53),
        )
        .await
        .unwrap();
        // Le journal compte les événements de sécurité (ajout seul).
        let n: (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_visio_journal WHERE session_id = $1 AND action_code IN ('exclusion', 'jeton_refuse')",
        )
        .bind(s)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        assert!(n.0 >= 1);
    }
}

// ---- Lot VI1c : salle d'un rendez-vous (`visio_rdv.rs`) ------------------------------------------------------------

mod rdv {
    use super::*;
    use chrono::{DateTime, Duration, Utc};
    use ent_visio::port::{DemandeJeton, ErreurMedia, JetonMedia, ServeurMedia};
    use ent_visio::RoleSalle;

    /// Double du serveur média : un jeton factice, aucun réseau.
    struct Faux;
    impl ServeurMedia for Faux {
        fn emettre_jeton(&self, d: &DemandeJeton) -> Result<JetonMedia, ErreurMedia> {
            Ok(JetonMedia {
                jeton: format!("jeton:{}", d.salle),
                expire_le: d.valide_jusqu_a,
            })
        }
        fn appliquer_droits(
            &self,
            _: &str,
            _: Uuid,
            _: ent_visio::DroitsMedia,
        ) -> Result<(), ErreurMedia> {
            Ok(())
        }
        fn retirer(&self, _: &str, _: Uuid) -> Result<(), ErreurMedia> {
            Ok(())
        }
        fn fermer(&self, _: &str) -> Result<(), ErreurMedia> {
            Ok(())
        }
    }

    /// Un rendez-vous réservé entre le professeur du labo et le parent de Léa, qui a lieu autour de `milieu`.
    async fn creneau(ent: &PgEnt, cast: &crate::seed::LaboCast, milieu: DateTime<Utc>) -> Uuid {
        let etab = cast.etablissement_id;
        let classe: Uuid =
            sqlx::query_scalar("SELECT id FROM ent_classe WHERE etablissement_id = $1 LIMIT 1")
                .bind(etab)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap();
        let (rencontre, id) = (Uuid::new_v4(), Uuid::new_v4());
        sqlx::query(
            "INSERT INTO ent_rencontre (id, etablissement_id, titre, classe_id, statut, cree_par) \
             VALUES ($1, $2, 'VI1c', $3, 'ouverte', $4)",
        )
        .bind(rencontre)
        .bind(etab)
        .bind(classe)
        .bind(cast.prof.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO ent_creneau_rdv (id, etablissement_id, rencontre_id, enseignant_user_id, debut, fin, statut, \
               reserve_par_user_id, eleve_id, reserve_le) VALUES ($1, $2, $3, $4, $5, $6, 'reserve', $7, $8, now())",
        )
        .bind(id)
        .bind(etab)
        .bind(rencontre)
        .bind(cast.prof.user_id)
        .bind(milieu - Duration::minutes(5))
        .bind(milieu + Duration::minutes(5))
        .bind(cast.parent_lea.user_id)
        .bind(cast.eleve_lea_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        id
    }

    #[tokio::test]
    async fn hote_ouvre_parent_attend_puis_est_admis() {
        let Some((ent, cast)) = labo().await else {
            return;
        };
        let etab = cast.etablissement_id;
        let maintenant = Utc::now();
        let k = creneau(&ent, &cast, maintenant).await;
        let (prof, parent) = (cast.prof.user_id, cast.parent_lea.user_id);
        // Le parent arrive avant l'hôte : refusé (conflit), rien n'est créé.
        assert!(matches!(
            ent.visio_rejoindre_rdv_a(etab, parent, "parent", k, &Faux, maintenant)
                .await,
            Err(EntDbError::Refus(RefusMetier::Conflit, _))
        ));
        // L'hôte ouvre la session et reçoit un jeton.
        let h = ent
            .visio_rejoindre_rdv_a(etab, prof, "prof", k, &Faux, maintenant)
            .await
            .unwrap();
        let session = match h {
            EntreeVisio::Admis {
                role,
                jeton,
                session_id,
                ..
            } => {
                assert_eq!(role, RoleSalle::Hote);
                assert!(jeton.jeton.starts_with("jeton:s-"));
                session_id
            }
            autre => panic!("l'hôte doit être admis : {autre:?}"),
        };
        // Le parent attend : aucun jeton ; même réponse à un second appel.
        for _ in 0..2 {
            assert!(matches!(
                ent.visio_rejoindre_rdv_a(etab, parent, "parent", k, &Faux, maintenant)
                    .await
                    .unwrap(),
                EntreeVisio::EnAttente { .. }
            ));
        }
        // Seul l'hôte admet ; le parent ne le peut pas, un tiers ne voit pas la salle.
        assert!(ent
            .visio_admettre_rdv_a(etab, parent, "parent", k, parent, maintenant)
            .await
            .is_err());
        ent.visio_admettre_rdv_a(etab, prof, "prof", k, parent, maintenant)
            .await
            .unwrap();
        match ent
            .visio_rejoindre_rdv_a(etab, parent, "parent", k, &Faux, maintenant)
            .await
            .unwrap()
        {
            EntreeVisio::Admis {
                role, session_id, ..
            } => {
                assert_eq!(role, RoleSalle::Participant);
                assert_eq!(session_id, session);
            }
            autre => panic!("le parent doit être admis : {autre:?}"),
        }
        assert!(matches!(
            ent.visio_rejoindre_rdv_a(
                etab,
                cast.parent_tom.user_id,
                "parent",
                k,
                &Faux,
                maintenant
            )
            .await,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ));
    }

    #[tokio::test]
    async fn horaire_respecte() {
        let Some((ent, cast)) = labo().await else {
            return;
        };
        let etab = cast.etablissement_id;
        let k = creneau(&ent, &cast, Utc::now() + Duration::days(2)).await;
        // Trop tôt : la salle n'est pas ouverte (10 minutes avant le début seulement).
        assert!(matches!(
            ent.visio_rejoindre_rdv_a(etab, cast.prof.user_id, "prof", k, &Faux, Utc::now())
                .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }

    /// Double qui compte les fermetures de salle demandées au serveur média.
    struct Compte(std::sync::atomic::AtomicUsize);
    impl ServeurMedia for Compte {
        fn emettre_jeton(&self, d: &DemandeJeton) -> Result<JetonMedia, ErreurMedia> {
            Faux.emettre_jeton(d)
        }
        fn appliquer_droits(
            &self,
            _: &str,
            _: Uuid,
            _: ent_visio::DroitsMedia,
        ) -> Result<(), ErreurMedia> {
            Ok(())
        }
        fn retirer(&self, _: &str, _: Uuid) -> Result<(), ErreurMedia> {
            Ok(())
        }
        fn fermer(&self, _: &str) -> Result<(), ErreurMedia> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    #[tokio::test]
    async fn rdv_annule_ferme_la_session_et_la_salle_media() {
        let Some((ent, cast)) = labo().await else {
            return;
        };
        let etab = cast.etablissement_id;
        let maintenant = Utc::now();
        let k = creneau(&ent, &cast, maintenant).await;
        let media = Compte(std::sync::atomic::AtomicUsize::new(0));
        // Aucune salle encore : rien à fermer.
        assert!(!ent
            .visio_fermer_rdv_annule_a(etab, k, &media, maintenant)
            .await
            .unwrap());
        // L'hôte ouvre la session, puis le rendez-vous est annulé.
        ent.visio_rejoindre_rdv_a(etab, cast.prof.user_id, "prof", k, &media, maintenant)
            .await
            .unwrap();
        assert!(ent
            .visio_fermer_rdv_annule_a(etab, k, &media, maintenant)
            .await
            .unwrap());
        assert_eq!(media.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        let (cause, ouvertes): (Option<String>, i64) = sqlx::query_as(
            "SELECT (SELECT se.motif_fermeture_code FROM ent_visio_session se \
                      JOIN ent_visio_salle sa ON sa.etablissement_id = se.etablissement_id AND sa.id = se.salle_id \
                     WHERE se.etablissement_id = $1 AND sa.contexte_id = $2), \
                    (SELECT count(*) FROM ent_visio_participation p \
                       JOIN ent_visio_session se ON se.etablissement_id = p.etablissement_id AND se.id = p.session_id \
                       JOIN ent_visio_salle sa ON sa.etablissement_id = se.etablissement_id AND sa.id = se.salle_id \
                      WHERE p.etablissement_id = $1 AND sa.contexte_id = $2 AND p.sortie_le IS NULL)",
        )
        .bind(etab)
        .bind(k)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        assert_eq!(cause.as_deref(), Some("contexte_annule"));
        assert_eq!(ouvertes, 0);
        // Idempotent : plus de session ouverte, pas de seconde fermeture.
        assert!(!ent
            .visio_fermer_rdv_annule_a(etab, k, &media, maintenant)
            .await
            .unwrap());
        assert_eq!(media.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
