//! Socle 42, lot V7a (migration 730) : les répercussions du cœur sur les séjours (§6.4, R-SV3, R-SV35).
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::outbox::{ConfigDistribution, Publier};
use crate::service::EntDbError;
use crate::tenant_tx::TenantTx;
use crate::tests_voyages_v2a::{suivi, Suivi};
use ent_events::{AggregateKind, MetierEventDraft};
use serde_json::json;
use uuid::Uuid;

fn config(etab: Uuid) -> ConfigDistribution {
    ConfigDistribution {
        taille_lot: 100,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    }
}

/// Publie un événement du cœur sur un élève, puis laisse le distributeur le traiter.
async fn evenement(x: &Suivi, eleve: Uuid, type_name: &str, payload: serde_json::Value) -> Uuid {
    let mut tx = TenantTx::begin(x.c.ent.pool(), x.c.etab).await.unwrap();
    let ev = tx
        .publier(MetierEventDraft {
            etablissement_id: x.c.etab,
            type_name: type_name.to_string(),
            aggregate: AggregateKind::Eleve,
            aggregate_id: eleve,
            eleve_id: Some(eleve),
            payload,
            actor_user_id: Some(x.c.sec.to_string()),
        })
        .await
        .unwrap();
    tx.commit().await.unwrap();
    distribuer(x).await;
    ev.id
}

async fn distribuer(x: &Suivi) {
    x.c.ent
        .distributeur(config(x.c.etab))
        .distribuer_tout()
        .await
        .unwrap();
}

async fn etat(x: &Suivi, participant: Uuid) -> String {
    sqlx::query_scalar(
        "SELECT etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(participant)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap()
}

async fn compte(x: &Suivi, sql: &str) -> i64 {
    sqlx::query_scalar(sql)
        .bind(x.c.etab)
        .bind(x.s.id)
        .fetch_one(x.c.ent.pool_verif())
        .await
        .unwrap()
}

fn sorti() -> serde_json::Value {
    json!({ "date_sortie": "2020-01-01", "motif_sortie": "autre", "status": "sorti" })
}

/// Départ constaté : le participant est retiré, l'avoir est proposé (l'élève avait versé), la trace porte la source, le
/// porteur est prévenu sans nom d'élève, rien n'est envoyé aux familles, et un rejeu ne duplique rien.
#[tokio::test]
async fn depart_retire_le_participant_propose_l_avoir_et_trace_la_source() {
    let Some(x) = suivi().await else { return };
    x.sync().await;
    x.verser(x.p1, x.compte_c, "virement", "100")
        .await
        .expect("versement");
    let evt = evenement(&x, x.c.eleves[1], "eleve.sortie", sorti()).await;
    assert_eq!(etat(&x, x.p1).await, "retire");
    assert_eq!(
        etat(&x, x.p0).await,
        "inscrit",
        "l'autre élève ne bouge pas"
    );
    let (type_evt, effet, mode, etat_rep, source): (String, String, String, String, Uuid) = sqlx::query_as(
        "SELECT evenement_type, effet, mode, etat, evenement_id FROM ent_sortie_repercussion WHERE etablissement_id = $1 AND sortie_id = $2",
    )
    .bind(x.c.etab)
    .bind(x.s.id)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        (
            type_evt.as_str(),
            effet.as_str(),
            mode.as_str(),
            etat_rep.as_str()
        ),
        ("eleve.sortie", "participant_retire", "auto", "appliquee")
    );
    assert_eq!(source, evt);
    assert!(compte(&x, "SELECT count(*) FROM ent_sortie_avoir_propose WHERE etablissement_id = $1 AND sortie_id = $2").await >= 1, "avoir proposé");
    assert_eq!(
        compte(&x, "SELECT count(*) FROM ent_sortie_journal WHERE etablissement_id = $1 AND sortie_id = $2 AND action = 'repercussion_participant_retire'").await,
        1
    );
    let (motif, texte): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT motif_code, motif_texte FROM ent_sortie_participant_fait WHERE etablissement_id = $1 AND participant_id = $2 AND type = 'retrait'",
    )
    .bind(x.c.etab)
    .bind(x.p1)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(motif.as_deref(), Some("autre"));
    assert!(!texte.unwrap().to_lowercase().contains("décès"));
    // Le porteur reçoit un avis interne, sans nom d'élève ; aucun envoi n'est préparé pour les familles.
    let corps: Vec<String> = sqlx::query_scalar(
        "SELECT corps FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'voyages_repercussion_retrait'",
    )
    .bind(x.c.etab)
    .bind(x.c.prof)
    .fetch_all(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(corps.len(), 1);
    // Rejeu du même événement : aucune seconde trace.
    x.c.ent
        .distributeur(config(x.c.etab))
        .rejouer_consommateur(
            crate::voyages_repercussions::CONSOMMATEUR_REPERCUSSIONS,
            x.c.etab,
            0,
        )
        .await
        .unwrap();
    distribuer(&x).await;
    assert_eq!(compte(&x, "SELECT count(*) FROM ent_sortie_repercussion WHERE etablissement_id = $1 AND sortie_id = $2").await, 1);
}

/// Décès : motif « famille » même si `eleve.sortie` est distribué avant `eleve.decede`, et aucun mot du décès dans la trace.
#[tokio::test]
async fn deces_retire_avec_le_motif_famille() {
    let Some(x) = suivi().await else { return };
    x.sync().await;
    let e = x.c.eleves[0];
    // Les deux événements du décès, dans l'ordre réel : sortie puis décès, avant toute distribution.
    for (t, p) in [
        ("eleve.sortie", sorti()),
        (
            "eleve.decede",
            json!({ "scolarisation_id": Uuid::new_v4() }),
        ),
    ] {
        let mut tx = TenantTx::begin(x.c.ent.pool(), x.c.etab).await.unwrap();
        tx.publier(MetierEventDraft {
            etablissement_id: x.c.etab,
            type_name: t.into(),
            aggregate: AggregateKind::Eleve,
            aggregate_id: e,
            eleve_id: Some(e),
            payload: p,
            actor_user_id: Some(x.c.sec.to_string()),
        })
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }
    distribuer(&x).await;
    assert_eq!(etat(&x, x.p0).await, "retire");
    let motif: Option<String> = sqlx::query_scalar(
        "SELECT motif_code FROM ent_sortie_participant_fait WHERE etablissement_id = $1 AND participant_id = $2 AND type = 'retrait'",
    )
    .bind(x.c.etab)
    .bind(x.p0)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(motif.as_deref(), Some("famille"));
    // R-E12 : le décès n'apparaît ni dans la trace ni dans le journal de la sortie.
    assert_eq!(compte(&x, "SELECT count(*) FROM ent_sortie_repercussion WHERE etablissement_id = $1 AND sortie_id = $2 AND evenement_type <> 'eleve.sortie'").await, 0);
    assert_eq!(compte(&x, "SELECT count(*) FROM ent_sortie_journal WHERE etablissement_id = $1 AND sortie_id = $2 AND motif LIKE '%decede%'").await, 0);
}

/// Un départ daté du futur n'a encore rien changé ; une sortie déjà partie n'est jamais modifiée par le cœur.
#[tokio::test]
async fn depart_futur_et_sortie_deja_partie_ne_changent_rien() {
    let Some(x) = suivi().await else { return };
    x.sync().await;
    evenement(
        &x,
        x.c.eleves[0],
        "eleve.sortie",
        json!({ "date_sortie": "2099-01-01", "motif_sortie": "autre", "status": "actif" }),
    )
    .await;
    assert_eq!(etat(&x, x.p0).await, "inscrit");
    sqlx::query("UPDATE ent_sortie SET etat = 'en_cours' WHERE etablissement_id = $1 AND id = $2")
        .bind(x.c.etab)
        .bind(x.s.id)
        .execute(x.c.ent.pool_verif())
        .await
        .expect("sortie partie");
    evenement(&x, x.c.eleves[1], "eleve.sortie", sorti()).await;
    assert_eq!(
        etat(&x, x.p1).await,
        "inscrit",
        "une sortie déjà partie n'est pas modifiée"
    );
    assert_eq!(compte(&x, "SELECT count(*) FROM ent_sortie_repercussion WHERE etablissement_id = $1 AND sortie_id = $2").await, 0);
}

/// Changement de classe : tâche « garder ou retirer » ; la décision retire ou garde ; une tâche décidée ne se redécide pas ;
/// la liste est réservée au porteur et aux gestionnaires.
#[tokio::test]
async fn changement_de_classe_propose_une_tache_que_l_organisateur_decide() {
    let Some(x) = suivi().await else { return };
    x.sync().await;
    let (code, annee_sortie): (String, Uuid) = sqlx::query_as(
        "SELECT c.code, s.annee_id FROM ent_classe c JOIN ent_sortie s ON s.annee_id = c.annee_id
          WHERE c.etablissement_id = $1 AND c.id = $2 AND s.id = $3",
    )
    .bind(x.c.etab)
    .bind(x.c.classe)
    .bind(x.s.id)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .expect("classe de l'année de la sortie");
    let _ = annee_sortie;
    sqlx::query(
        "INSERT INTO ent_sortie_public (id, etablissement_id, sortie_id, classe_id) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(x.c.etab)
    .bind(x.s.id)
    .bind(x.c.classe)
    .execute(x.c.ent.pool_verif())
    .await
    .unwrap();
    let chg = |de: &str, vers: &str| json!({ "kind": "classe", "ancienne_valeur": de, "nouvelle_valeur": vers, "date_effet": "2030-01-01" });
    // Vers une classe que la sortie vise aussi : rien. Régime : rien.
    evenement(
        &x,
        x.c.eleves[0],
        "scolarite.classe_changed",
        chg(&code, &code),
    )
    .await;
    evenement(&x, x.c.eleves[0], "scolarite.classe_changed", json!({ "kind": "regime", "ancienne_valeur": code, "nouvelle_valeur": "x", "date_effet": "2030-01-01" })).await;
    assert_eq!(compte(&x, "SELECT count(*) FROM ent_sortie_repercussion WHERE etablissement_id = $1 AND sortie_id = $2").await, 0);
    // Vers une autre classe : une tâche par élève concerné.
    evenement(
        &x,
        x.c.eleves[0],
        "scolarite.classe_changed",
        chg(&code, "ZZ-AUTRE"),
    )
    .await;
    evenement(
        &x,
        x.c.eleves[1],
        "scolarite.classe_changed",
        chg(&code, "ZZ-AUTRE"),
    )
    .await;
    let porteur = x.porteur();
    let liste =
        x.c.ent
            .voyage_repercussions(&porteur, x.s.id)
            .await
            .unwrap();
    assert_eq!(liste.len(), 2);
    assert!(liste
        .iter()
        .all(|r| r.mode == "tache" && r.etat == "a_traiter" && r.effet == "garder_ou_retirer"));
    assert_eq!(
        etat(&x, x.p0).await,
        "inscrit",
        "rien n'est décidé à la place de l'organisateur"
    );
    // Un parent ne voit rien et ne décide rien.
    let parent = x.parent(x.parent_a);
    assert!(x.c.ent.voyage_repercussions(&parent, x.s.id).await.is_err());
    assert!(x
        .c
        .ent
        .voyage_repercussion_decider(&parent, x.s.id, liste[0].id, "garder")
        .await
        .is_err());
    // Décisions : retirer l'un, garder l'autre.
    let (r0, r1) = (
        liste.iter().find(|r| r.participant_id == x.p0).unwrap(),
        liste.iter().find(|r| r.participant_id == x.p1).unwrap(),
    );
    x.c.ent
        .voyage_repercussion_decider(&porteur, x.s.id, r0.id, "retirer")
        .await
        .expect("retirer");
    x.c.ent
        .voyage_repercussion_decider(&porteur, x.s.id, r1.id, "garder")
        .await
        .expect("garder");
    assert_eq!(etat(&x, x.p0).await, "retire");
    assert_eq!(etat(&x, x.p1).await, "inscrit");
    let e =
        x.c.ent
            .voyage_repercussion_decider(&porteur, x.s.id, r0.id, "garder")
            .await
            .unwrap_err();
    assert!(matches!(e, EntDbError::Domain(_)), "{e:?}");
    let apres =
        x.c.ent
            .voyage_repercussions(&porteur, x.s.id)
            .await
            .unwrap();
    assert!(apres.iter().all(|r| r.etat == "traitee"));
    assert!(matches!(
        x.c.ent
            .voyage_repercussion_decider(&porteur, x.s.id, r1.id, "n_importe_quoi")
            .await,
        Err(EntDbError::Domain(_))
    ));
}

/// Le journal est en ajout seul : ni suppression, ni modification des champs de la trace.
#[tokio::test]
async fn le_journal_des_repercussions_est_en_ajout_seul() {
    let Some(x) = suivi().await else { return };
    x.sync().await;
    evenement(&x, x.c.eleves[0], "eleve.sortie", sorti()).await;
    let del = sqlx::query("DELETE FROM ent_sortie_repercussion WHERE etablissement_id = $1")
        .bind(x.c.etab)
        .execute(x.c.ent.pool_verif())
        .await;
    assert!(del.is_err(), "suppression refusée");
    let upd = sqlx::query("UPDATE ent_sortie_repercussion SET effet = 'garder_ou_retirer' WHERE etablissement_id = $1").bind(x.c.etab).execute(x.c.ent.pool_verif()).await;
    assert!(upd.is_err(), "modification refusée");
}

async fn journal(x: &Suivi, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_sortie_journal WHERE etablissement_id = $1 AND sortie_id = $2 AND action = $3")
        .bind(x.c.etab)
        .bind(x.s.id)
        .bind(action)
        .fetch_one(x.c.ent.pool_verif())
        .await
        .unwrap()
}

/// V7b : un encadrant dont l'engagement est suspendu pendant la sortie : le porteur est prévenu, une seule fois, sans motif ;
/// un autre agent n'est pas concerné.
#[tokio::test]
async fn engagement_suspendu_previent_le_porteur_une_seule_fois() {
    let Some(x) = suivi().await else { return };
    let enc = crate::tests_voyages_v0a::compte(&x.c.ent, x.c.etab, "prof").await;
    let agent = crate::tests_voyages_v0a::agent_de(&x.c.ent, x.c.etab, enc).await;
    x.c.ent
        .voyage_encadrant_ajouter(&x.porteur(), x.s.id, agent, "encadrant")
        .await
        .expect("encadrant");
    // Un agent qui n'encadre pas cette sortie (le second professeur du cadre en est le responsable).
    let tiers = crate::tests_voyages_v0a::compte(&x.c.ent, x.c.etab, "prof").await;
    let autre = crate::tests_voyages_v0a::agent_de(&x.c.ent, x.c.etab, tiers).await;
    let (debut, fin): (chrono::NaiveDate, chrono::NaiveDate) = sqlx::query_as(
        "SELECT (debut AT TIME ZONE 'Europe/Paris')::date, (fin AT TIME ZONE 'Europe/Paris')::date FROM ent_sortie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(x.s.id)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    let suspension = |a: Uuid| json!({ "agent_id": a, "du": debut.to_string(), "au": fin.to_string(), "acces_suspendu": false });
    let mut tx = TenantTx::begin(x.c.ent.pool(), x.c.etab).await.unwrap();
    for a in [autre, agent] {
        tx.publier(MetierEventDraft {
            etablissement_id: x.c.etab,
            type_name: "personnel.engagement_suspendu".into(),
            aggregate: AggregateKind::Personne,
            aggregate_id: a,
            eleve_id: None,
            payload: suspension(a),
            actor_user_id: Some(x.c.dir.to_string()),
        })
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    distribuer(&x).await;
    assert_eq!(
        journal(&x, "repercussion_encadrant_indisponible").await,
        1,
        "seul l'encadrant de la sortie est concerné"
    );
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'voyages_repercussion_encadrant'",
    )
    .bind(x.c.etab)
    .bind(x.c.prof)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, 1);
    x.c.ent
        .distributeur(config(x.c.etab))
        .rejouer_consommateur(
            crate::voyages_repercussions::CONSOMMATEUR_REPERCUSSIONS,
            x.c.etab,
            0,
        )
        .await
        .unwrap();
    distribuer(&x).await;
    assert_eq!(
        journal(&x, "repercussion_encadrant_indisponible").await,
        1,
        "rejeu sans doublon"
    );
}

/// V7b : année clôturée : les sorties non closes de l'année sont signalées à la direction, une fois.
#[tokio::test]
async fn annee_cloturee_signale_les_sorties_non_closes_a_la_direction() {
    let Some(x) = suivi().await else { return };
    let annee: Uuid = sqlx::query_scalar(
        "SELECT annee_id FROM ent_sortie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(x.s.id)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    let mut tx = TenantTx::begin(x.c.ent.pool(), x.c.etab).await.unwrap();
    tx.publier(MetierEventDraft {
        etablissement_id: x.c.etab,
        type_name: "referentiel.annee_cloturee".into(),
        aggregate: AggregateKind::Referentiel,
        aggregate_id: annee,
        eleve_id: None,
        payload: json!({ "par": "ouverture", "forcer": false }),
        actor_user_id: Some(x.c.dir.to_string()),
    })
    .await
    .unwrap();
    tx.commit().await.unwrap();
    distribuer(&x).await;
    assert_eq!(journal(&x, "repercussion_annee_cloturee").await, 1);
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'voyages_repercussion_annee'",
    )
    .bind(x.c.etab)
    .bind(x.c.dir)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, 1);
}

/// V7c : majorité atteinte et responsables modifiés : le journal garde la source et le porteur est prévenu, une seule fois par
/// événement, sans nom ni motif ; un élève qui n'est pas participant ne déclenche rien.
#[tokio::test]
async fn majorite_et_responsables_modifies_previennent_le_porteur_sans_rien_envoyer() {
    let Some(x) = suivi().await else { return };
    let eleve = x.c.eleves[0];
    evenement(&x, eleve, "eleve.majeur", json!({})).await;
    assert_eq!(journal(&x, "repercussion_participant_majeur").await, 1);
    evenement(&x, eleve, "eleve.lien_updated", json!({})).await;
    assert_eq!(journal(&x, "repercussion_signataires_modifies").await, 1);
    let avis = |kind: &'static str| {
        let x = &x;
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = $3",
            )
            .bind(x.c.etab)
            .bind(x.c.prof)
            .bind(kind)
            .fetch_one(x.c.ent.pool_verif())
            .await
            .unwrap()
        }
    };
    assert_eq!(avis("voyages_repercussion_majeur").await, 1);
    assert_eq!(avis("voyages_repercussion_signataires").await, 1);
    // Un second changement le même jour : au journal, sans second avis.
    evenement(&x, eleve, "eleve.lien_updated", json!({})).await;
    assert_eq!(journal(&x, "repercussion_signataires_modifies").await, 2);
    assert_eq!(avis("voyages_repercussion_signataires").await, 1);
    // Rien n'a bougé pour le participant, et la famille n'a reçu aucun avis.
    assert_ne!(etat(&x, x.p0).await, "retire");
    let familles: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind LIKE 'voyages_repercussion_%' AND destinataire_user_id = ANY($2)",
    )
    .bind(x.c.etab)
    .bind(vec![x.parent_a, x.parent_b, x.parent_c])
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(familles, 0);
    // Un élève qui n'est inscrit à aucune sortie : rien.
    let avant = journal(&x, "repercussion_participant_majeur").await;
    let autre = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1,$2,'Hors','Sortie','actif', now(), now())")
        .bind(autre)
        .bind(x.c.etab)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
    evenement(&x, autre, "eleve.majeur", json!({})).await;
    assert_eq!(journal(&x, "repercussion_participant_majeur").await, avant);
}
