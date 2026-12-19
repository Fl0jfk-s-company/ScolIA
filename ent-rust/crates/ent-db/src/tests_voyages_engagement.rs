//! Socle 42, lot VE-A (migration 746) : engagement des familles dans leur espace, contre la base locale de test.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**. Sous-module de `tests_voyages_v1` (il
//! réutilise son cadre : sortie facultative, campagne ouverte, titulaires).

use super::*;

fn parent_a(c: &Cadre) -> Acteur<'static> {
    c.a(c.parent, Role::Parent)
}

#[tokio::test]
async fn ve_a_invitations_apercu_confirmation_sans_doublon_et_droits() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Londres").await;
    let prof = c.prof_a();
    // Campagne fermée : rien à émettre.
    assert!(est_refus(&c.ent.voyage_engagement_envoyer(&prof, s.id, true).await.unwrap_err()));
    c.campagne(s.id, false, false).await;
    let ap = c.ent.voyage_engagement_apercu(&prof, s.id).await.unwrap();
    assert_eq!(ap.participants, 3);
    assert!(ap.a_emettre >= 1);
    // Sans confirmation : refus ; accueil : jamais le détail.
    assert!(est_refus(&c.ent.voyage_engagement_envoyer(&prof, s.id, false).await.unwrap_err()));
    assert!(c.ent.voyage_engagement_envoyer(&c.a(c.accueil, Role::Accueil), s.id, true).await.is_err());
    assert_eq!(c.ent.voyage_engagement_apercu(&prof, s.id).await.unwrap().deja_actives, 0);
    let fait = c.ent.voyage_engagement_envoyer(&prof, s.id, true).await.unwrap();
    assert_eq!((fait.a_emettre, fait.deja_actives), (0, ap.a_emettre));
    // Jamais de doublon d'une invitation active.
    let encore = c.ent.voyage_engagement_envoyer(&prof, s.id, true).await.unwrap();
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
    assert!(c.ent.voyages_engagements_famille(&parent).await.unwrap().is_empty());
    c.ent.voyage_engagement_envoyer(&prof, s.id, true).await.unwrap();
    let mes = c.ent.voyages_engagements_famille(&parent).await.unwrap();
    assert!(!mes.is_empty() && mes.iter().all(|e| e.titre == "Voyage Londres" && e.signable && e.decision.is_none()));
    let p0 = c.participant(s.id, c.eleves[0]).await;
    // Le personnel n'a pas d'engagement ; un parent ne lit que ses enfants.
    assert!(est_introuvable(&c.ent.voyage_engagement_lire(&prof, s.id, p0).await.unwrap_err()));
    let v = c.ent.voyage_engagement_lire(&parent, s.id, p0).await.unwrap();
    assert_eq!(v.participant_id, p0);
    let ics = c.ent.voyage_engagement_ics(&parent, s.id, p0).await.unwrap();
    assert!(ics.contains("SUMMARY:Voyage Londres") && ics.contains("BEGIN:VEVENT"));
    // Décision inconnue : refus. Bonne décision : le moteur d'exigences répond, le participant est prêt.
    assert!(c.ent.voyage_engagement_signer(&parent, s.id, p0, "peut-etre").await.is_err());
    assert_eq!(c.ent.voyage_engagement_signer(&parent, s.id, p0, "accepte").await.unwrap(), "remplie");
    assert_eq!(c.etat_participant(s.id, c.eleves[0]).await, "pret");
    let (decision, sha, ouverte): (String, String, bool) = sqlx::query_as(
        "SELECT decision, vue_sha256, ouverte_le IS NOT NULL FROM ent_sortie_invitation WHERE participant_id = $1 AND decision IS NOT NULL",
    )
    .bind(p0)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!((decision.as_str(), sha.len(), ouverte), ("accepte", 64, true));
    // On ne répond pas deux fois ; la liste montre la décision.
    assert!(est_refus(&c.ent.voyage_engagement_signer(&parent, s.id, p0, "refuse").await.unwrap_err()));
    let apres = c.ent.voyage_engagement_lire(&parent, s.id, p0).await.unwrap();
    assert_eq!(apres.decision.as_deref(), Some("accepte"));
    assert!(!apres.signable);
}

#[tokio::test]
async fn ve_a_refus_bloque_revocation_et_cloisonnement() {
    let (Some(c), Some(autre)) = (cadre().await, cadre().await) else { return };
    let s = c.facultative("Voyage Londres").await;
    let prof = c.prof_a();
    c.campagne(s.id, false, false).await;
    let parent = parent_a(&c);
    c.ent.voyage_engagement_envoyer(&prof, s.id, true).await.unwrap();
    let p0 = c.participant(s.id, c.eleves[0]).await;
    // Un refus bloque : le participant n'est pas prêt.
    assert_eq!(c.ent.voyage_engagement_signer(&parent, s.id, p0, "refuse").await.unwrap(), "refusee");
    assert_ne!(c.etat_participant(s.id, c.eleves[0]).await, "pret");
    // Cloisonnement : un autre établissement ne gère ni ne lit rien.
    assert!(autre.ent.voyage_engagement_suivi(&autre.prof_a(), s.id).await.is_err());
    assert!(autre.ent.voyage_engagement_lire(&parent_a(&autre), s.id, p0).await.is_err());
    // Révocation : seules les invitations non signées tombent ; l'invitation signée reste lisible.
    let revoquees = c.ent.voyage_engagement_revoquer(&prof, s.id, None).await.unwrap();
    let _ = revoquees;
    assert!(c.ent.voyage_engagement_lire(&parent, s.id, p0).await.is_ok());
    assert_eq!(c.ent.voyage_engagement_apercu(&prof, s.id).await.unwrap().deja_actives, 1, "seule l'invitation signée reste active");
}
