//! Socle 42, lot VE-A (migration 746) : engagement des familles dans leur espace, contre la base locale de test.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**. Sous-module de `tests_voyages_v1` (il
//! réutilise son cadre : sortie facultative, campagne ouverte, titulaires).

use super::*;

fn parent_a(c: &Cadre) -> Acteur<'static> {
    c.a(c.parent, Role::Parent)
}

/// Le prix affiché à ce signataire : l'accord porte dessus et le serveur refuse s'il a changé.
async fn prix_vu(c: &Cadre, a: &Acteur<'_>, sortie: Uuid, participant: Uuid) -> Option<i64> {
    c.ent
        .voyage_engagement_lire(a, sortie, participant)
        .await
        .ok()
        .and_then(|v| v.prix_centimes)
}

#[tokio::test]
async fn ve_a_invitations_apercu_confirmation_sans_doublon_et_droits() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Londres").await;
    let prof = c.prof_a();
    // Campagne fermée : rien à émettre.
    assert!(est_refus(
        &c.ent
            .voyage_engagement_envoyer(&prof, s.id, true)
            .await
            .unwrap_err()
    ));
    c.campagne(s.id, false, false).await;
    let ap = c.ent.voyage_engagement_apercu(&prof, s.id).await.unwrap();
    assert_eq!(ap.participants, 3);
    assert!(ap.a_emettre >= 1);
    // Sans confirmation : refus ; accueil : jamais le détail.
    assert!(est_refus(
        &c.ent
            .voyage_engagement_envoyer(&prof, s.id, false)
            .await
            .unwrap_err()
    ));
    assert!(c
        .ent
        .voyage_engagement_envoyer(&c.a(c.accueil, Role::Accueil), s.id, true)
        .await
        .is_err());
    assert_eq!(
        c.ent
            .voyage_engagement_apercu(&prof, s.id)
            .await
            .unwrap()
            .deja_actives,
        0
    );
    let fait = c
        .ent
        .voyage_engagement_envoyer(&prof, s.id, true)
        .await
        .unwrap();
    assert_eq!((fait.a_emettre, fait.deja_actives), (0, ap.a_emettre));
    // Jamais de doublon d'une invitation active.
    let encore = c
        .ent
        .voyage_engagement_envoyer(&prof, s.id, true)
        .await
        .unwrap();
    assert_eq!(encore.deja_actives, ap.a_emettre);
    let suivi = c.ent.voyage_engagement_suivi(&prof, s.id).await.unwrap();
    assert_eq!(suivi.len(), 3);
    assert!(suivi.iter().all(|l| l.acceptees == 0 && l.refusees == 0));
}

#[tokio::test]
async fn ve_a_famille_voit_ses_enfants_signe_une_fois_et_preuve() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Londres").await;
    let prof = c.prof_a();
    c.campagne(s.id, false, false).await;
    let parent = parent_a(&c);
    // Avant l'invitation : rien.
    assert!(c
        .ent
        .voyages_engagements_famille(&parent)
        .await
        .unwrap()
        .is_empty());
    c.ent
        .voyage_engagement_envoyer(&prof, s.id, true)
        .await
        .unwrap();
    let mes = c.ent.voyages_engagements_famille(&parent).await.unwrap();
    assert!(
        !mes.is_empty()
            && mes
                .iter()
                .all(|e| e.titre == "Voyage Londres" && e.signable && e.decision.is_none())
    );
    let p0 = c.participant(s.id, c.eleves[0]).await;
    // Le personnel n'a pas d'engagement ; un parent ne lit que ses enfants.
    assert!(est_introuvable(
        &c.ent
            .voyage_engagement_lire(&prof, s.id, p0)
            .await
            .unwrap_err()
    ));
    let v = c
        .ent
        .voyage_engagement_lire(&parent, s.id, p0)
        .await
        .unwrap();
    assert_eq!(v.participant_id, p0);
    let ics = c
        .ent
        .voyage_engagement_ics(&parent, s.id, p0)
        .await
        .unwrap();
    assert!(ics.contains("SUMMARY:Voyage Londres") && ics.contains("BEGIN:VEVENT"));
    // Décision inconnue : refus. Bonne décision : le moteur d'exigences répond, le participant est prêt.
    assert!(c
        .ent
        .voyage_engagement_signer(&parent, s.id, p0, "peut-etre", None)
        .await
        .is_err());
    // Le prix affiché n'est plus le bon : l'accord est refusé, rien n'est écrit.
    let autre_prix = Some(v.prix_centimes.unwrap_or(0) + 100);
    assert!(est_refus(
        &c.ent
            .voyage_engagement_signer(&parent, s.id, p0, "accepte", autre_prix)
            .await
            .unwrap_err()
    ));
    assert!(
        c.ent
            .voyage_engagement_lire(&parent, s.id, p0)
            .await
            .unwrap()
            .signable
    );
    assert_eq!(
        c.ent
            .voyage_engagement_signer(&parent, s.id, p0, "accepte", v.prix_centimes)
            .await
            .unwrap(),
        "remplie"
    );
    assert_eq!(c.etat_participant(s.id, c.eleves[0]).await, "pret");
    let (decision, sha, ouverte): (String, String, bool) = sqlx::query_as(
        "SELECT decision, vue_sha256, ouverte_le IS NOT NULL FROM ent_sortie_invitation WHERE participant_id = $1 AND decision IS NOT NULL",
    )
    .bind(p0)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!(
        (decision.as_str(), sha.len(), ouverte),
        ("accepte", 64, true)
    );
    // On ne répond pas deux fois ; la liste montre la décision.
    assert!(est_refus(
        &c.ent
            .voyage_engagement_signer(&parent, s.id, p0, "refuse", None)
            .await
            .unwrap_err()
    ));
    let apres = c
        .ent
        .voyage_engagement_lire(&parent, s.id, p0)
        .await
        .unwrap();
    assert_eq!(apres.decision.as_deref(), Some("accepte"));
    assert!(!apres.signable);
}

#[tokio::test]
async fn ve_a_refus_bloque_revocation_et_cloisonnement() {
    let (Some(c), Some(autre)) = (cadre().await, cadre().await) else {
        return;
    };
    let s = c.facultative("Voyage Londres").await;
    let prof = c.prof_a();
    c.campagne(s.id, false, false).await;
    let parent = parent_a(&c);
    c.ent
        .voyage_engagement_envoyer(&prof, s.id, true)
        .await
        .unwrap();
    let p0 = c.participant(s.id, c.eleves[0]).await;
    // Un refus bloque : le participant n'est pas prêt.
    assert_eq!(
        c.ent
            .voyage_engagement_signer(&parent, s.id, p0, "refuse", None)
            .await
            .unwrap(),
        "refusee"
    );
    assert_ne!(c.etat_participant(s.id, c.eleves[0]).await, "pret");
    // Cloisonnement : un autre établissement ne gère ni ne lit rien.
    assert!(autre
        .ent
        .voyage_engagement_suivi(&autre.prof_a(), s.id)
        .await
        .is_err());
    assert!(autre
        .ent
        .voyage_engagement_lire(&parent_a(&autre), s.id, p0)
        .await
        .is_err());
    // Révocation : seules les invitations non signées tombent ; l'invitation signée reste lisible.
    let revoquees = c
        .ent
        .voyage_engagement_revoquer(&prof, s.id, None)
        .await
        .unwrap();
    let _ = revoquees;
    assert!(c
        .ent
        .voyage_engagement_lire(&parent, s.id, p0)
        .await
        .is_ok());
    assert_eq!(
        c.ent
            .voyage_engagement_apercu(&prof, s.id)
            .await
            .unwrap()
            .deja_actives,
        1,
        "seule l'invitation signée reste active"
    );
}

// ═════════════════════════ Lot VE-A2 : lectures du désaccord et du guichet ═════════════════════════

#[tokio::test]
async fn ve_b_desaccords_en_attente_direction_seule_et_signataires_qualifies() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Rome").await;
    c.campagne(s.id, false, false).await;
    let p0 = c.participant(s.id, c.eleves[0]).await;
    let (_, pere) = c.titulaire_de(c.eleves[0]).await;
    // Rien à trancher au départ.
    assert!(c
        .ent
        .voyage_desaccords_en_attente(&c.dir_a(), s.id)
        .await
        .unwrap()
        .is_empty());
    c.ent
        .voyage_desaccord_declarer(&c.prof_a(), s.id, p0, pere)
        .await
        .unwrap();
    // La direction voit le désaccord et son auteur ; l'organisateur et l'accueil ne voient rien.
    let l = c
        .ent
        .voyage_desaccords_en_attente(&c.dir_a(), s.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].participant_id, p0);
    assert!(l[0].declare_par.is_some());
    assert!(est_forbidden(
        &c.ent
            .voyage_desaccords_en_attente(&c.prof_a(), s.id)
            .await
            .unwrap_err()
    ));
    assert!(est_introuvable(
        &c.ent
            .voyage_desaccords_en_attente(&c.a(c.accueil, Role::Accueil), s.id)
            .await
            .unwrap_err()
    ));
    // Une fois tranché, il quitte la liste.
    c.ent
        .voyage_desaccord_decider(&c.dir_a(), s.id, p0, "Décision motivée")
        .await
        .unwrap();
    assert!(c
        .ent
        .voyage_desaccords_en_attente(&c.dir_a(), s.id)
        .await
        .unwrap()
        .is_empty());
    // Signataires : titulaires avec autorité seulement ; refusé à l'accueil.
    let sg = c
        .ent
        .voyage_signataires(&c.a(c.sec, Role::Administratif), s.id)
        .await
        .unwrap();
    let ligne = sg.iter().find(|x| x.participant_id == p0).unwrap();
    assert!(ligne.signataires.iter().any(|x| x.personne_id == pere));
    assert!(est_introuvable(
        &c.ent
            .voyage_signataires(&c.a(c.accueil, Role::Accueil), s.id)
            .await
            .unwrap_err()
    ));
}

#[tokio::test]
async fn ve_a2_un_titulaire_s_oppose_depuis_son_espace() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Prague").await;
    let prof = c.prof_a();
    c.campagne(s.id, false, false).await;
    // Le père est rattaché AVANT l'envoi : sans invitation, pas d'engagement.
    let (pere_user, _) = c.titulaire_de(c.eleves[0]).await;
    c.ent
        .voyage_engagement_envoyer(&prof, s.id, true)
        .await
        .unwrap();
    let p0 = c.participant(s.id, c.eleves[0]).await;
    let pere = c.a(pere_user, Role::Parent);
    // La mère accepte ; le père s'oppose.
    c.ent
        .voyage_engagement_signer(
            &parent_a(&c),
            s.id,
            p0,
            "accepte",
            prix_vu(&c, &parent_a(&c), s.id, p0).await,
        )
        .await
        .unwrap();
    // Le personnel n'a pas d'engagement ; un autre enfant n'est pas atteignable.
    assert!(est_introuvable(
        &c.ent
            .voyage_engagement_opposer(&prof, s.id, p0)
            .await
            .unwrap_err()
    ));
    let avant: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1")
            .bind(c.parent)
            .fetch_one(c.ent.pool())
            .await
            .unwrap();
    let dir = c.dir_a();
    let notifs_dir = |kind: &'static str| {
        let (pool, user) = (c.ent.pool().clone(), dir.user_id);
        async move {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = $2")
                .bind(user)
                .bind(kind)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let taches_ouvertes = || async {
        let mut tx = crate::tenant_tx::TenantTx::begin(c.ent.pool(), dir.etablissement_id)
            .await
            .unwrap();
        let l = crate::afaire_sources::taches_ouvertes_sql(
            &mut tx,
            dir.etablissement_id,
            "voyages.desaccord_a_decider",
            Some(&[p0]),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        l.len()
    };
    assert_eq!(notifs_dir("voyages.desaccord_a_decider").await, 0);
    assert_eq!(taches_ouvertes().await, 0);
    c.ent
        .voyage_engagement_opposer(&pere, s.id, p0)
        .await
        .unwrap();
    assert_eq!(c.etat_participant(s.id, c.eleves[0]).await, "bloque");
    // Ni le journal (porteur, direction) ni la base ne gardent le nom ou le compte du père hors du fait d'exigence.
    for lecteur in [c.prof_a(), c.dir_a()] {
        let journal = c.ent.voyage_journal(&lecteur, s.id).await.unwrap();
        let ligne = journal
            .iter()
            .find(|j| j.action == "desaccord_declare")
            .unwrap();
        assert!(ligne.acteur_nom.is_none(), "{:?}", ligne.acteur_nom);
    }
    let traces: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM ent_sortie_journal WHERE sortie_id = $1 AND action = 'desaccord_declare' AND acteur_user_id = $2)
              + (SELECT count(*) FROM ent_sortie_participant_fait WHERE participant_id = $3 AND acteur_user_id = $2)",
    )
    .bind(s.id)
    .bind(pere_user)
    .bind(p0)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!(traces, 0);
    // La direction est prévenue (une fois) et a une tâche « À faire » ; le texte ne dit ni l'élève ni le responsable.
    assert_eq!(notifs_dir("voyages.desaccord_a_decider").await, 1);
    assert_eq!(taches_ouvertes().await, 1);
    let corps: String = sqlx::query_scalar("SELECT corps FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'voyages.desaccord_a_decider'")
        .bind(dir.user_id)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert!(!corps.to_lowercase().contains("léa") && !corps.contains("Voyage Londres"));
    // Recommencer ne change rien et reçoit la même réponse ; la mère n'est pas notifiée de la position du père.
    c.ent
        .voyage_engagement_opposer(&pere, s.id, p0)
        .await
        .unwrap();
    let declarations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_exigence x JOIN ent_sortie_exigence_fait f ON f.exigence_id = x.id
          WHERE x.participant_id = $1 AND f.type = 'declaration_desaccord'",
    )
    .bind(p0)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!(declarations, 1);
    // La famille ne lit ni « prêt » ni « bloqué ».
    let vus = c.ent.voyages_famille(&pere).await.unwrap();
    assert!(
        vus.iter().all(|v| v.etat_participant == "inscrit"),
        "{vus:?}"
    );
    let l = c
        .ent
        .voyage_desaccords_en_attente(&c.dir_a(), s.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    let apres: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1")
            .bind(c.parent)
            .fetch_one(c.ent.pool())
            .await
            .unwrap();
    assert_eq!(
        apres, avant,
        "la mère n'est pas informée de la position du père"
    );
    assert_eq!(
        notifs_dir("voyages.desaccord_a_decider").await,
        1,
        "pas de doublon"
    );
    c.ent
        .voyage_desaccord_decider(&c.dir_a(), s.id, p0, "Décision motivée")
        .await
        .unwrap();
    assert_eq!(c.etat_participant(s.id, c.eleves[0]).await, "pret");
    assert_eq!(
        taches_ouvertes().await,
        0,
        "la tâche se ferme à la décision"
    );
    // Une opposition tranchée ne se rejoue pas.
    assert!(est_refus(
        &c.ent
            .voyage_engagement_opposer(&pere, s.id, p0)
            .await
            .unwrap_err()
    ));
    assert_eq!(c.etat_participant(s.id, c.eleves[0]).await, "pret");
}

#[tokio::test]
async fn ve_a4_cloture_des_inscriptions_alerte_liste_officielle_et_messages_lus() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Rome").await;
    let prof = c.prof_a();
    c.campagne(s.id, false, false).await;
    c.ent
        .voyage_engagement_envoyer(&prof, s.id, true)
        .await
        .unwrap();
    let parent = parent_a(&c);
    let p0 = c.participant(s.id, c.eleves[0]).await;
    // Ouvertes : l'organisateur le voit ; un parent ne gère rien.
    assert!(
        !c.ent
            .voyage_inscriptions_etat(&prof, s.id)
            .await
            .unwrap()
            .closes
    );
    assert!(c.ent.voyage_inscriptions_etat(&parent, s.id).await.is_err());
    assert!(
        c.ent
            .voyage_inscriptions_rouvrir(&prof, s.id)
            .await
            .is_err(),
        "rien à rouvrir"
    );
    // Clôture anticipée (idempotente) : l'acceptation est refusée à la famille, le refus reste possible.
    assert!(
        c.ent
            .voyage_inscriptions_cloturer(&prof, s.id)
            .await
            .unwrap()
            .anticipee
    );
    assert!(
        c.ent
            .voyage_inscriptions_cloturer(&prof, s.id)
            .await
            .unwrap()
            .closes
    );
    // Avis à la comptabilité : refusé à un parent ; rejoué le même jour, il ne double pas le message.
    assert!(c
        .ent
        .voyage_cloture_prevenir_compta(&parent, s.id)
        .await
        .is_err());
    let n = c
        .ent
        .voyage_cloture_prevenir_compta(&prof, s.id)
        .await
        .unwrap();
    assert!(n >= 1);
    assert_eq!(
        c.ent
            .voyage_cloture_prevenir_compta(&prof, s.id)
            .await
            .unwrap(),
        n
    );
    let messages: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification_envoi WHERE cle_dedup LIKE $1 AND canal = 'email'",
    )
    .bind(format!("cloture-compta:{}:%", s.id))
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!(messages, n as i64, "un seul message par compte et par jour");
    assert!(est_refus(
        &c.ent
            .voyage_engagement_signer(
                &parent,
                s.id,
                p0,
                "accepte",
                prix_vu(&c, &parent, s.id, p0).await
            )
            .await
            .unwrap_err()
    ));
    // Alerte : signatures encore bloquantes, une seule fois, pour l'organisateur.
    let maintenant = chrono::Utc::now();
    sqlx::query("UPDATE ent_sortie SET debut = now() + interval '10 days', fin = now() + interval '11 days' WHERE id = $1")
        .bind(s.id)
        .execute(c.ent.pool())
        .await
        .ok();
    sqlx::query(
        "UPDATE ent_sortie SET etat = 'ouverte' WHERE id = $1 AND etat NOT IN ('ouverte', 'prete')",
    )
    .bind(s.id)
    .execute(c.ent.pool())
    .await
    .ok();
    c.ent
        .voyages_rappels_traiter(c.dir_a().etablissement_id, maintenant)
        .await
        .unwrap();
    c.ent
        .voyages_rappels_traiter(c.dir_a().etablissement_id, maintenant)
        .await
        .unwrap();
    let alertes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sortie_rappel WHERE sortie_id = $1 AND code = 'signatures_en_attente'")
        .bind(s.id)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(alertes, 1, "une alerte, jamais en double");
    // Réouverture possible tant que la date limite n'est pas dépassée ; dépassée, il faut la modifier d'abord.
    assert!(
        !c.ent
            .voyage_inscriptions_rouvrir(&prof, s.id)
            .await
            .unwrap()
            .closes
    );
    sqlx::query("UPDATE ent_sortie SET inscription_limite = (now() - interval '2 days')::date WHERE id = $1")
        .bind(s.id)
        .execute(c.ent.pool())
        .await
        .unwrap_or_else(|_| panic!("la date limite est modifiable"));
    assert!(
        c.ent
            .voyage_inscriptions_etat(&prof, s.id)
            .await
            .unwrap()
            .closes
    );
    assert!(est_refus(
        &c.ent
            .voyage_inscriptions_rouvrir(&prof, s.id)
            .await
            .unwrap_err()
    ));
    // Liste officielle : PDF journalisé, réservé à la gestion.
    let d = c
        .ent
        .voyage_liste_officielle_pdf(&prof, s.id)
        .await
        .unwrap();
    assert_eq!(d.type_, "liste_officielle");
    assert!(c
        .ent
        .voyage_liste_officielle_pdf(&parent, s.id)
        .await
        .is_err());
    // « Tout marquer comme lu » : seulement mes messages de séjour.
    let avant: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind LIKE 'voyages%' AND lu_le IS NULL")
        .bind(c.parent)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    let n = c.ent.voyages_messages_marquer_lus(&parent).await.unwrap();
    assert_eq!(n as i64, avant);
    assert_eq!(
        c.ent.voyages_messages_marquer_lus(&parent).await.unwrap(),
        0
    );
}

#[tokio::test]
async fn ve_a5_une_sortie_annulee_n_est_plus_a_signer_ni_signable() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Madrid").await;
    let prof = c.prof_a();
    c.campagne(s.id, false, false).await;
    c.ent
        .voyage_engagement_envoyer(&prof, s.id, true)
        .await
        .unwrap();
    let parent = parent_a(&c);
    let p0 = c.participant(s.id, c.eleves[0]).await;
    assert!(!c
        .ent
        .voyages_engagements_famille(&parent)
        .await
        .unwrap()
        .is_empty());
    sqlx::query("UPDATE ent_sortie SET etat = 'annulee' WHERE id = $1")
        .bind(s.id)
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert!(
        c.ent
            .voyages_engagements_famille(&parent)
            .await
            .unwrap()
            .is_empty(),
        "plus proposée"
    );
    assert!(
        c.ent
            .voyage_engagement_signer(
                &parent,
                s.id,
                p0,
                "accepte",
                prix_vu(&c, &parent, s.id, p0).await
            )
            .await
            .is_err(),
        "plus signable"
    );
}

#[tokio::test]
async fn ve_a6_un_eleve_majeur_est_invite_et_repond_avec_son_compte() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Berlin").await;
    let prof = c.prof_a();
    maj_identite(
        &c,
        c.eleves[0],
        "date_naissance = (ent_aujourdhui_etab(etablissement_id) - interval '19 years')::date",
    )
    .await;
    let eleve_user = compte(&c.ent, c.etab, "eleve").await;
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(c.etab)
    .bind(c.eleves[0])
    .bind(eleve_user)
    .execute(c.ent.pool())
    .await
    .unwrap();
    c.campagne(s.id, false, false).await;
    c.ent
        .voyage_engagement_envoyer(&prof, s.id, true)
        .await
        .unwrap();
    let p0 = c.participant(s.id, c.eleves[0]).await;
    let invites: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.eleve_id FROM ent_sortie_invitation i JOIN ent_personne p ON p.id = i.personne_id WHERE i.participant_id = $1",
    )
    .bind(p0)
    .fetch_all(c.ent.pool())
    .await
    .unwrap();
    assert_eq!(
        invites,
        vec![c.eleves[0]],
        "l'élève majeur seul, pas ses parents"
    );
    let eleve = c.a(eleve_user, Role::Eleve);
    let mes = c.ent.voyages_engagements_famille(&eleve).await.unwrap();
    assert!(mes.iter().any(|e| e.participant_id == p0 && e.signable));
    assert!(c
        .ent
        .voyages_engagements_famille(&parent_a(&c))
        .await
        .unwrap()
        .iter()
        .all(|e| e.participant_id != p0));
    c.ent
        .voyage_engagement_lire(&eleve, s.id, p0)
        .await
        .unwrap();
    assert_eq!(
        c.ent
            .voyage_engagement_signer(
                &eleve,
                s.id,
                p0,
                "accepte",
                prix_vu(&c, &eleve, s.id, p0).await
            )
            .await
            .unwrap(),
        "remplie"
    );
    assert_eq!(c.etat_participant(s.id, c.eleves[0]).await, "pret");
}

/// D-342 : la sortie dit où sera l'enfant et à quelle heure. Un parent visé par une interdiction, quel qu'en soit l'objet, n'est
/// pas invité ; invité avant l'interdiction, il ne lit, ne télécharge et ne signe plus rien.
#[tokio::test]
async fn ve_a_parent_interdit_ni_invite_ni_lecteur() {
    let Some(c) = cadre().await else { return };
    for objet in ["remise", "visite", "contact_eleve", "communication"] {
        let invite_avant = c.facultative("Voyage Londres").await;
        let invite_apres = c.facultative("Voyage Rome").await;
        c.campagne(invite_avant.id, false, false).await;
        c.campagne(invite_apres.id, false, false).await;
        let prof = c.prof_a();
        let parent = parent_a(&c);
        c.ent
            .voyage_engagement_envoyer(&prof, invite_avant.id, true)
            .await
            .unwrap();
        let p = c.participant(invite_avant.id, c.eleves[0]).await;
        assert!(
            c.ent
                .voyage_engagement_lire(&parent, invite_avant.id, p)
                .await
                .is_ok(),
            "témoin : lisible avant l'interdiction"
        );
        let a_emettre = c
            .ent
            .voyage_engagement_apercu(&prof, invite_apres.id)
            .await
            .unwrap()
            .a_emettre;

        let interdiction = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
             VALUES ($1,$2,$3,$4,ARRAY[$5],'decision_justice','Prévenir la direction', ent_aujourdhui_etab($2), $6)",
        )
        .bind(interdiction)
        .bind(c.etab)
        .bind(c.eleves[0])
        .bind(c.personne(c.parent).await)
        .bind(objet)
        .bind(c.dir)
        .execute(c.ent.pool())
        .await
        .unwrap();

        let mes = c.ent.voyages_engagements_famille(&parent).await.unwrap();
        assert!(mes.iter().all(|e| e.participant_id != p), "{objet}");
        assert!(
            est_introuvable(
                &c.ent
                    .voyage_engagement_lire(&parent, invite_avant.id, p)
                    .await
                    .unwrap_err()
            ),
            "{objet}"
        );
        assert!(
            est_introuvable(
                &c.ent
                    .voyage_engagement_ics(&parent, invite_avant.id, p)
                    .await
                    .unwrap_err()
            ),
            "{objet}"
        );
        assert!(
            est_introuvable(
                &c.ent
                    .voyage_engagement_signer(&parent, invite_avant.id, p, "accepte", None)
                    .await
                    .unwrap_err()
            ),
            "{objet}"
        );
        let apres = c
            .ent
            .voyage_engagement_apercu(&prof, invite_apres.id)
            .await
            .unwrap();
        assert_eq!(
            apres.a_emettre,
            a_emettre - 1,
            "{objet} : le parent interdit n'est plus à inviter"
        );
        c.ent
            .voyage_engagement_envoyer(&prof, invite_apres.id, true)
            .await
            .unwrap();
        let invite: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_sortie_invitation WHERE sortie_id = $1 AND participant_id = $2 AND personne_id = $3)")
            .bind(invite_apres.id)
            .bind(c.participant(invite_apres.id, c.eleves[0]).await)
            .bind(c.personne(c.parent).await)
            .fetch_one(c.ent.pool())
            .await
            .unwrap();
        assert!(!invite, "{objet}");

        // Rubrique « activités » rouverte par la direction (6455) : il lit la sortie, il ne signe pas et n'est pas invité.
        if objet != "communication" {
            let lien: Uuid = sqlx::query_scalar("SELECT id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
                .bind(c.etab)
                .bind(c.eleves[0])
                .bind(c.parent)
                .fetch_one(c.ent.pool())
                .await
                .unwrap();
            let regler = |ouverte: bool| ent_types::dossier_droits_parents::ReglerRubriquesBody {
                rubriques: vec![ent_types::dossier_droits_parents::ReglageRubrique {
                    code: "activites".into(),
                    ouverte,
                }],
                motif: "Droit d'être informé".into(),
            };
            c.ent
                .regler_rubriques_lien_for_actor(c.etab, c.dir, "direction", lien, &regler(true))
                .await
                .unwrap();
            let vue = c
                .ent
                .voyage_engagement_lire(&parent, invite_avant.id, p)
                .await
                .expect("rubrique rouverte : lisible");
            assert!(!vue.signable, "{objet}");
            assert!(
                c.ent
                    .voyage_engagement_signer(&parent, invite_avant.id, p, "accepte", None)
                    .await
                    .is_err(),
                "{objet} : ne signe pas"
            );
            let encore = c
                .ent
                .voyage_engagement_apercu(&prof, invite_apres.id)
                .await
                .unwrap();
            assert_eq!(encore.a_emettre, 0, "{objet} : toujours pas à inviter");
        }

        // Interdiction levée : l'invitation d'origine redevient lisible.
        sqlx::query("DELETE FROM ent_eleve_interdiction WHERE id = $1")
            .bind(interdiction)
            .execute(c.ent.pool())
            .await
            .unwrap();
        assert!(
            c.ent
                .voyage_engagement_lire(&parent, invite_avant.id, p)
                .await
                .is_ok(),
            "{objet}"
        );
    }
}

/// D-342 : rubrique « activités » rouverte sous interdiction, le parent lit la sortie mais ne s'y oppose pas.
#[tokio::test]
async fn ve_a2_parent_interdit_rubrique_rouverte_ne_s_oppose_pas() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Vienne").await;
    c.campagne(s.id, false, false).await;
    let (pere_user, _) = c.titulaire_de(c.eleves[0]).await;
    c.ent
        .voyage_engagement_envoyer(&c.prof_a(), s.id, true)
        .await
        .unwrap();
    let p = c.participant(s.id, c.eleves[0]).await;
    let pere = c.a(pere_user, Role::Parent);
    c.ent
        .voyage_engagement_signer(
            &parent_a(&c),
            s.id,
            p,
            "accepte",
            prix_vu(&c, &parent_a(&c), s.id, p).await,
        )
        .await
        .unwrap();

    let interdiction = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4,ARRAY['remise'],'decision_justice','Prévenir la direction', ent_aujourdhui_etab($2), $5)",
    )
    .bind(interdiction)
    .bind(c.etab)
    .bind(c.eleves[0])
    .bind(c.personne(pere_user).await)
    .bind(c.dir)
    .execute(c.ent.pool())
    .await
    .unwrap();
    let lien: Uuid = sqlx::query_scalar("SELECT id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(c.etab)
        .bind(c.eleves[0])
        .bind(pere_user)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    let ouvrir = ent_types::dossier_droits_parents::ReglerRubriquesBody {
        rubriques: vec![ent_types::dossier_droits_parents::ReglageRubrique {
            code: "activites".into(),
            ouverte: true,
        }],
        motif: "Droit d'être informé".into(),
    };
    c.ent
        .regler_rubriques_lien_for_actor(c.etab, c.dir, "direction", lien, &ouvrir)
        .await
        .unwrap();
    assert!(c.ent.voyage_engagement_lire(&pere, s.id, p).await.is_ok());
    assert!(est_refus(
        &c.ent
            .voyage_engagement_opposer(&pere, s.id, p)
            .await
            .unwrap_err()
    ));
    assert!(c
        .ent
        .voyage_desaccords_en_attente(&c.dir_a(), s.id)
        .await
        .unwrap()
        .is_empty());

    // Témoin : interdiction levée, l'opposition passe.
    sqlx::query("DELETE FROM ent_eleve_interdiction WHERE id = $1")
        .bind(interdiction)
        .execute(c.ent.pool())
        .await
        .unwrap();
    c.ent
        .voyage_engagement_opposer(&pere, s.id, p)
        .await
        .unwrap();
}

/// Récapitulatif par commune (subventions) : réservé à qui gère, sans fiche protégée pour un tiers, sans adresse protégée.
#[tokio::test]
async fn recap_communes_droits_fiche_protegee_et_adresse_protegee() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Londres").await;
    sqlx::query("UPDATE ent_sortie SET etat = 'prete' WHERE id = $1")
        .bind(s.id)
        .execute(c.ent.pool())
        .await
        .unwrap();
    for a in [parent_a(&c), c.prof_a(), c.a(c.accueil, Role::Accueil)] {
        assert!(est_forbidden(
            &c.ent.voyages_recap_communes(&a, None).await.unwrap_err()
        ));
    }
    // Deux élèves habitent la même commune ; le troisième n'a pas d'adresse connue.
    let mut personnes = Vec::new();
    for eleve in &c.eleves[..2] {
        let (personne, foyer, adresse) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1, $2, 'Petit', 'Lou', $3)")
            .bind(personne)
            .bind(c.etab)
            .bind(eleve)
            .execute(c.ent.pool())
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, 'Foyer')",
        )
        .bind(foyer)
        .bind(c.etab)
        .execute(c.ent.pool())
        .await
        .unwrap();
        sqlx::query("INSERT INTO ent_foyer_membre (id, etablissement_id, foyer_id, personne_id, du) VALUES ($1, $2, $3, $4, '2026-01-01')")
            .bind(Uuid::new_v4())
            .bind(c.etab)
            .bind(foyer)
            .bind(personne)
            .execute(c.ent.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_adresse (id, etablissement_id, voie, code_postal, commune_libelle) VALUES ($1, $2, '1 rue des Lilas', '50000', 'Saint-Lô')")
            .bind(adresse)
            .bind(c.etab)
            .execute(c.ent.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_foyer_adresse (id, etablissement_id, foyer_id, adresse_id, du, nature) VALUES ($1, $2, $3, $4, '2026-01-01', 'creation')")
            .bind(Uuid::new_v4())
            .bind(c.etab)
            .bind(foyer)
            .bind(adresse)
            .execute(c.ent.pool())
            .await
            .unwrap();
        personnes.push(personne);
    }
    let compta = c.a(c.compta, Role::Compta);
    let forme = |r: &crate::voyages_recap::RecapCommunes| -> Vec<(String, usize)> {
        r.communes
            .iter()
            .map(|x| (x.commune.clone(), x.eleves.len()))
            .collect()
    };
    let r = c.ent.voyages_recap_communes(&compta, None).await.unwrap();
    assert_eq!(
        forme(&r),
        [
            ("Saint-Lô".to_string(), 2),
            ("Commune non renseignée".to_string(), 1)
        ]
    );
    assert!(c
        .ent
        .voyages_recap_communes_csv(&compta, None)
        .await
        .unwrap()
        .contains("Saint-Lô;"));

    // Adresse protégée : la commune disparaît pour tous, l'élève reste compté.
    sqlx::query("INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine) VALUES ($1, $2, $3, 'enc:v1:x', 'saisie')")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(personnes[0])
        .execute(c.ent.pool())
        .await
        .unwrap();
    let r = c
        .ent
        .voyages_recap_communes(&c.dir_a(), None)
        .await
        .unwrap();
    assert_eq!(
        forme(&r),
        [
            ("Saint-Lô".to_string(), 1),
            ("Commune non renseignée".to_string(), 2)
        ]
    );

    // Fiche sous confidentialité renforcée : absente pour la comptabilité, présente pour la direction.
    c.ent
        .poser_confidentialite_a(
            "direction",
            crate::eleve_confidentialite::PoserConfidentialite {
                etablissement_id: c.etab,
                eleve_id: c.eleves[1],
                motif: "Mesure de protection".into(),
                mesures: vec![],
                du: None,
                au: None,
                acteur: c.dir,
            },
            chrono::Utc::now(),
        )
        .await
        .unwrap();
    let r = c.ent.voyages_recap_communes(&compta, None).await.unwrap();
    assert!(r
        .communes
        .iter()
        .flat_map(|x| &x.eleves)
        .all(|e| e.eleve_id != c.eleves[1]));
    assert_eq!(forme(&r), [("Commune non renseignée".to_string(), 2)]);
    assert_eq!(
        forme(
            &c.ent
                .voyages_recap_communes(&c.dir_a(), None)
                .await
                .unwrap()
        )
        .len(),
        2
    );
}
