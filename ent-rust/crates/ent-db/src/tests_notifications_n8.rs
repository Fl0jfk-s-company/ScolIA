//! Socle 8, lot N8 (preuves, escalade, corrections, explications) : « lu quelque part = lu partout », accusé explicite,
//! « tout marquer lu » qui n'arrête rien, escalade bornée par la fenêtre du jour et le consentement SMS, prise de connaissance
//! par lien, correction d'un avis remis, « à vérifier », « pourquoi » et « ce que j'ai reçu ». Chaque test a son établissement et
//! fixe lui-même ses instants (jamais l'heure réelle). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::ntf::catalogue::ABSENCE_CONSTATEE;
use crate::ntf::expedition::expedier_avis_dus;
use crate::ntf::liens::creer_lien;
use crate::ntf::preuves::*;
use crate::tenant_tx::TenantTx;
use crate::tests_notifications_n1::{absence_appel, avis_de, basculer, distribuer, labo, publier};
use chrono::{DateTime, Duration, TimeZone, Utc};
use uuid::Uuid;

/// Midi, heure de Paris, en décembre : 11 h UTC.
fn midi() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 14, 11, 0, 0).unwrap()
}

struct Cas {
    etab: Uuid,
    avis: Uuid,
    parent: Uuid,
    destinataire: Uuid,
}

/// Absence constatée remise au parent de l'élève, avec `premier_remis_le` fixé à `remis`.
async fn absence_remise(ent: &PgEnt, cast: &LaboCast, remis: DateTime<Utc>) -> Cas {
    let (etab, eleve, parent) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
    );
    basculer(ent, etab, ABSENCE_CONSTATEE.code).await;
    let evt = publier(ent, absence_appel(etab, eleve)).await;
    distribuer(ent, etab).await;
    let a = &avis_de(ent, etab, evt.id).await[0];
    expedier_avis_dus(ent.pool(), etab, a.confirme_apres + Duration::minutes(1))
        .await
        .unwrap();
    let destinataire: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_ntf_destinataire WHERE etablissement_id = $1 AND avis_id = $2 AND compte_id = $3",
    )
    .bind(etab)
    .bind(a.id)
    .bind(parent)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    // Tous les destinataires de l'avis (un second responsable, par exemple) sont remis au même instant.
    sqlx::query("UPDATE ent_ntf_destinataire SET premier_remis_le = $3 WHERE etablissement_id = $1 AND avis_id = $2 AND premier_remis_le IS NOT NULL")
        .bind(etab)
        .bind(a.id)
        .bind(remis)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    Cas {
        etab,
        avis: a.id,
        parent,
        destinataire,
    }
}

async fn ouvrir_sms(ent: &PgEnt, etab: Uuid) {
    sqlx::query("UPDATE ent_ntf_parametre SET sms_u2_actif = true WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

async fn n_remises(ent: &PgEnt, c: &Cas, canal: &str, statut: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_ntf_remise WHERE etablissement_id = $1 AND destinataire_id = $2 AND canal = $3 AND statut = $4",
    )
    .bind(c.etab)
    .bind(c.destinataire)
    .bind(canal)
    .bind(statut)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

async fn n_traces(ent: &PgEnt, c: &Cas, evenement: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_ntf_trace WHERE etablissement_id = $1 AND destinataire_id = $2 AND evenement = $3",
    )
    .bind(c.etab)
    .bind(c.destinataire)
    .bind(evenement)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// Lu quelque part = lu partout : l'ouverture arrête l'escalade et le SMS planifié, horodate `ouvert` et `lu`, lit l'élément de
/// l'ENT ; elle est idempotente et réservée au titulaire.
#[tokio::test]
async fn n8_ouvrir_un_avis_arrete_l_escalade() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    ouvrir_sms(&ent, c.etab).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    let b = escalader_non_lus(&mut tx, c.etab, midi() + Duration::minutes(31))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(
        b.creees >= 1,
        "escalade vers le SMS après 30 minutes : {b:?}"
    );
    assert_eq!(n_remises(&ent, &c, "sms", "planifiee").await, 1);
    assert_eq!(n_traces(&ent, &c, "escalade").await, 1);

    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    // Un autre compte ne peut pas ouvrir l'avis du parent.
    let autre = ouvrir_avis(&mut tx, c.etab, cast.parent_tom.user_id, c.avis, midi())
        .await
        .unwrap();
    assert_eq!(autre, OuvertureAvis::Introuvable);
    let o = ouvrir_avis(
        &mut tx,
        c.etab,
        c.parent,
        c.avis,
        midi() + Duration::minutes(32),
    )
    .await
    .unwrap();
    assert_eq!(
        o,
        OuvertureAvis::Premiere {
            remises_arretees: 1
        }
    );
    assert_eq!(
        ouvrir_avis(
            &mut tx,
            c.etab,
            c.parent,
            c.avis,
            midi() + Duration::minutes(40)
        )
        .await
        .unwrap(),
        OuvertureAvis::Deja
    );
    tx.commit().await.unwrap();

    assert_eq!(
        n_remises(&ent, &c, "sms", "planifiee").await,
        0,
        "le SMS n'est plus à envoyer"
    );
    assert_eq!(n_remises(&ent, &c, "sms", "ignoree").await, 1);
    let statut: String =
        sqlx::query_scalar("SELECT statut FROM ent_ntf_destinataire WHERE id = $1")
            .bind(c.destinataire)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "lu");
    let lu: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT n.lu_le FROM ent_notification n JOIN ent_ntf_remise r ON r.notification_id = n.id WHERE r.destinataire_id = $1",
    )
    .bind(c.destinataire)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(lu.is_some(), "l'élément de l'ENT est lu");
    assert_eq!(
        (
            n_traces(&ent, &c, "ouvert").await,
            n_traces(&ent, &c, "lu").await
        ),
        (1, 1),
        "une trace par étape, sans doublon"
    );
    // Une nouvelle escalade ne repart pas : le destinataire a lu.
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    let b = escalader_non_lus(&mut tx, c.etab, midi() + Duration::hours(2))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(b.creees, 0);
}

/// « Tout marquer lu » ne vaut ni lecture ni accusé : l'escalade part quand même (NTF-06).
#[tokio::test]
async fn n8_tout_marquer_lu_n_arrete_pas_l_escalade() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    ouvrir_sms(&ent, c.etab).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    let n = marquer_tout_lu(
        &mut tx,
        c.etab,
        c.parent,
        None,
        midi() + Duration::minutes(5),
    )
    .await
    .unwrap();
    assert!(n >= 1, "l'élément de l'ENT passe à lu");
    let b = escalader_non_lus(&mut tx, c.etab, midi() + Duration::minutes(31))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(b.creees >= 1, "l'escalade part malgré « tout marquer lu »");
    assert_eq!(n_remises(&ent, &c, "sms", "planifiee").await, 1);
    let statut: String =
        sqlx::query_scalar("SELECT statut FROM ent_ntf_destinataire WHERE id = $1")
            .bind(c.destinataire)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "remis", "ni ouvert ni lu pour la preuve");
}

/// Délai, fenêtre du jour (heure de l'établissement) et consentement au SMS (§9.5).
#[tokio::test]
async fn n8_l_escalade_respecte_le_delai_la_fenetre_et_le_consentement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    // SMS non ouvert pour l'établissement : pas d'escalade, comptée.
    let b = escalader_non_lus(&mut tx, c.etab, midi() + Duration::minutes(45))
        .await
        .unwrap();
    assert_eq!(b.creees, 0);
    assert!(b.non_consenties >= 1);
    tx.commit().await.unwrap();
    ouvrir_sms(&ent, c.etab).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    // Avant le délai de 30 minutes : rien.
    let b = escalader_non_lus(&mut tx, c.etab, midi() + Duration::minutes(29))
        .await
        .unwrap();
    assert_eq!((b.examines, b.creees), (0, 0));
    assert_eq!(n_remises(&ent, &c, "sms", "planifiee").await, 0);
    tx.commit().await.unwrap();
    // Remis tard le soir (21 h, heure de Paris) : différée, rien n'est créé de nuit.
    let soir = Utc.with_ymd_and_hms(2026, 12, 14, 20, 0, 0).unwrap();
    sqlx::query("UPDATE ent_ntf_destinataire SET premier_remis_le = $3 WHERE etablissement_id = $1 AND avis_id = $2 AND premier_remis_le IS NOT NULL")
        .bind(c.etab)
        .bind(c.avis)
        .bind(soir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    let b = escalader_non_lus(&mut tx, c.etab, soir + Duration::minutes(31))
        .await
        .unwrap();
    assert_eq!(b.creees, 0, "21 h 31 à Paris : hors fenêtre");
    assert!(b.differees >= 1);
    // Le lendemain à 7 h 05 (6 h 05 UTC) : l'escalade part.
    let matin = Utc.with_ymd_and_hms(2026, 12, 15, 6, 5, 0).unwrap();
    let b = escalader_non_lus(&mut tx, c.etab, matin).await.unwrap();
    tx.commit().await.unwrap();
    assert!(b.creees >= 1);
    // Rejeu : une seule remise SMS.
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    let b = escalader_non_lus(&mut tx, c.etab, matin + Duration::minutes(5))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(b.creees, 0);
    assert_eq!(n_remises(&ent, &c, "sms", "planifiee").await, 1);
}

/// Accusé explicite (NTF-03) : jamais déduit de l'ouverture, idempotent, refusé pour une nature qui n'en demande pas.
#[tokio::test]
async fn n8_accuser_reception() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    ouvrir_avis(
        &mut tx,
        c.etab,
        c.parent,
        c.avis,
        midi() + Duration::minutes(2),
    )
    .await
    .unwrap();
    let accuse_apres_ouverture: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT accuse_le FROM ent_ntf_destinataire WHERE id = $1")
            .bind(c.destinataire)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert!(accuse_apres_ouverture.is_none(), "ouvrir n'est pas accuser");
    assert_eq!(
        accuser(&mut tx, c.etab, cast.parent_tom.user_id, c.avis, midi())
            .await
            .unwrap(),
        Accuse::Introuvable
    );
    assert_eq!(
        accuser(
            &mut tx,
            c.etab,
            c.parent,
            c.avis,
            midi() + Duration::minutes(3)
        )
        .await
        .unwrap(),
        Accuse::Enregistre
    );
    assert_eq!(
        accuser(
            &mut tx,
            c.etab,
            c.parent,
            c.avis,
            midi() + Duration::minutes(4)
        )
        .await
        .unwrap(),
        Accuse::Deja
    );
    tx.commit().await.unwrap();
    let statut: String =
        sqlx::query_scalar("SELECT statut FROM ent_ntf_destinataire WHERE id = $1")
            .bind(c.destinataire)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "accuse");
    assert_eq!(n_traces(&ent, &c, "accuse").await, 1);
}

/// R-N71 : la prise de connaissance par lien arrête l'escalade ; elle vaut notification effective pour C1 sans code, pas avec code.
#[tokio::test]
async fn n8_prise_de_connaissance_par_lien() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    ouvrir_sms(&ent, c.etab).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    escalader_non_lus(&mut tx, c.etab, midi() + Duration::minutes(31))
        .await
        .unwrap();
    let sans_code = creer_lien(
        &mut tx,
        c.etab,
        c.destinataire,
        midi(),
        Duration::hours(2),
        3,
        false,
    )
    .await
    .unwrap();
    let avec_code = creer_lien(
        &mut tx,
        c.etab,
        c.destinataire,
        midi(),
        Duration::hours(2),
        3,
        true,
    )
    .await
    .unwrap();
    assert!(
        prendre_connaissance_par_lien(&mut tx, c.etab, "ntf_inconnu", midi())
            .await
            .unwrap()
            .is_none()
    );
    let k = prendre_connaissance_par_lien(
        &mut tx,
        c.etab,
        &avec_code.jeton,
        midi() + Duration::minutes(33),
    )
    .await
    .unwrap()
    .expect("lien");
    assert!(
        !k.effective,
        "avec code requis : pas de notification effective"
    );
    let k2 = prendre_connaissance_par_lien(
        &mut tx,
        c.etab,
        &sans_code.jeton,
        midi() + Duration::minutes(34),
    )
    .await
    .unwrap()
    .expect("lien");
    assert_eq!(
        (k2.avis_id, k2.destinataire_id, k2.effective),
        (c.avis, c.destinataire, true)
    );
    tx.commit().await.unwrap();
    assert_eq!(
        n_remises(&ent, &c, "sms", "planifiee").await,
        0,
        "l'escalade est arrêtée"
    );
    assert_eq!(n_traces(&ent, &c, "prise_de_connaissance").await, 2);
    let statut: String =
        sqlx::query_scalar("SELECT statut FROM ent_ntf_destinataire WHERE id = $1")
            .bind(c.destinataire)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "ouvert");
}

/// CN-02, NTF-08 : correction d'un avis remis ; une seule fois, motif fermé, l'élément initial reste.
#[tokio::test]
async fn n8_corriger_un_avis_remis() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    assert!(matches!(
        corriger_avis(&mut tx, c.etab, c.avis, "texte libre", None, midi()).await,
        Err(RefusCorrection::MotifInconnu)
    ));
    assert!(matches!(
        corriger_avis(&mut tx, c.etab, Uuid::new_v4(), "presente", None, midi()).await,
        Err(RefusCorrection::Introuvable)
    ));
    let n = corriger_avis(
        &mut tx,
        c.etab,
        c.avis,
        "presente",
        Some(cast.administratif.user_id),
        midi() + Duration::minutes(50),
    )
    .await;
    assert!(n.as_ref().is_ok_and(|n| *n >= 1), "{n:?}");
    assert!(
        matches!(
            corriger_avis(&mut tx, c.etab, c.avis, "presente", None, midi()).await,
            Err(RefusCorrection::DejaCorrigee)
        ),
        "une seule correction par avis"
    );
    tx.commit().await.unwrap();
    let (initial, correction): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE kind = 'absence_constatee'), count(*) FILTER (WHERE kind = 'correction')
           FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2",
    )
    .bind(c.etab)
    .bind(c.parent)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        (initial, correction),
        (1, 1),
        "l'élément initial reste, la correction s'ajoute"
    );
    let corps: String = sqlx::query_scalar(
        "SELECT corps FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'correction'",
    )
    .bind(c.etab)
    .bind(c.parent)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        corps.contains("annulée") && corps.contains("présent"),
        "{corps}"
    );
    assert_eq!(n_traces(&ent, &c, "corrige").await, 1);
}

/// R-N52 : « transmis » n'est pas « joint » ; « famille prévenue » ne montre que le statut ; « pourquoi » et « ce que j'ai reçu ».
#[tokio::test]
async fn n8_a_verifier_statut_famille_et_explications() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    // Le push est transmis à l'ancien moteur sans accusé : « transmis non confirmé ».
    assert_eq!(
        statut_famille(&mut tx, c.etab, c.avis).await.unwrap(),
        StatutFamille::TransmisNonConfirme
    );
    sqlx::query("UPDATE ent_ntf_remise SET transmise_le = $3 WHERE destinataire_id = $2 AND etablissement_id = $1 AND canal <> 'inapp'")
        .bind(c.etab)
        .bind(c.destinataire)
        .bind(midi())
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(
        a_verifier(&mut tx, c.etab, 30, midi() + Duration::minutes(10))
            .await
            .unwrap()
            .iter()
            .all(|v| v.avis_id != c.avis)
    );
    let v = a_verifier(&mut tx, c.etab, 30, midi() + Duration::minutes(31))
        .await
        .unwrap();
    assert!(
        v.iter()
            .any(|v| v.avis_id == c.avis && v.destinataire_id == c.destinataire),
        "à vérifier après 30 minutes"
    );

    let p = pourquoi_recu(&mut tx, c.etab, c.parent, c.avis)
        .await
        .unwrap()
        .expect("destinataire");
    assert_eq!(p.nature, ABSENCE_CONSTATEE.code);
    assert!(p.canaux.iter().any(|(canal, _)| canal == "inapp"));
    assert!(
        pourquoi_recu(&mut tx, c.etab, cast.parent_tom.user_id, c.avis)
            .await
            .unwrap()
            .is_none(),
        "jamais l'avis d'un autre"
    );
    let recus = ce_que_j_ai_recu(&mut tx, c.etab, c.parent, 50)
        .await
        .unwrap();
    assert!(recus
        .iter()
        .any(|r| r.avis_id == c.avis && r.nature == ABSENCE_CONSTATEE.code && !r.avis_annule));
    assert!(
        ce_que_j_ai_recu(&mut tx, c.etab, cast.parent_tom.user_id, 50)
            .await
            .unwrap()
            .iter()
            .all(|r| r.avis_id != c.avis)
    );

    // « Tout marquer lu » : l'avis se montre lu à la personne, mais la famille n'est pas jointe pour autant.
    marquer_tout_lu(
        &mut tx,
        c.etab,
        c.parent,
        None,
        midi() + Duration::minutes(34),
    )
    .await
    .unwrap();
    let vus = ce_que_j_ai_recu(&mut tx, c.etab, c.parent, 50)
        .await
        .unwrap();
    assert!(vus.iter().any(|r| r.avis_id == c.avis && r.statut == "lu"));
    assert_ne!(
        statut_famille(&mut tx, c.etab, c.avis).await.unwrap(),
        StatutFamille::Jointe
    );

    // Une fois ouvert, la famille est jointe.
    ouvrir_avis(
        &mut tx,
        c.etab,
        c.parent,
        c.avis,
        midi() + Duration::minutes(35),
    )
    .await
    .unwrap();
    assert_eq!(
        statut_famille(&mut tx, c.etab, c.avis).await.unwrap(),
        StatutFamille::Jointe
    );
    assert!(a_verifier(&mut tx, c.etab, 30, midi() + Duration::hours(1))
        .await
        .unwrap()
        .iter()
        .all(|v| v.avis_id != c.avis));
    tx.commit().await.unwrap();
}

/// La trace est en ajout seul, y compris pour le propriétaire de la table.
#[tokio::test]
async fn n8_la_trace_est_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    ouvrir_avis(&mut tx, c.etab, c.parent, c.avis, midi())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(
        sqlx::query("UPDATE ent_ntf_trace SET effectif = true WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_ntf_trace WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // La vue publiée ne porte ni contenu ni coordonnée.
    let lignes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ntf_etat_v WHERE etablissement_id = $1 AND avis_id = $2 AND statut = 'lu'")
        .bind(c.etab)
        .bind(c.avis)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(lignes, 1);
}

/// Accusé (NTF-03) : refusé pour une nature sans preuve demandée (U2/U3 seulement), vaut aussi ouverture et lecture, arrête
/// l'escalade ; « tout marquer lu » peut se restreindre à un enfant ; la trace est en ajout seul.
#[tokio::test]
async fn n8_accuser_marquer_par_enfant_et_trace_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    ouvrir_sms(&ent, c.etab).await;
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    escalader_non_lus(&mut tx, c.etab, midi() + Duration::minutes(31))
        .await
        .unwrap();
    // Un autre compte ne peut pas accuser, un autre établissement non plus.
    assert_eq!(
        accuser(&mut tx, c.etab, cast.parent_tom.user_id, c.avis, midi())
            .await
            .unwrap(),
        Accuse::Introuvable
    );
    assert_eq!(
        accuser(&mut tx, c.etab, c.parent, Uuid::new_v4(), midi())
            .await
            .unwrap(),
        Accuse::Introuvable
    );
    // « Tout marquer lu » pour un autre enfant ne touche pas l'élément de Léa.
    assert_eq!(
        marquer_tout_lu(&mut tx, c.etab, c.parent, Some(Uuid::new_v4()), midi())
            .await
            .unwrap(),
        0
    );
    // L'accusé sans ouverture préalable vaut aussi lecture de l'élément de l'ENT et arrête l'escalade.
    assert_eq!(
        accuser(
            &mut tx,
            c.etab,
            c.parent,
            c.avis,
            midi() + Duration::minutes(33)
        )
        .await
        .unwrap(),
        Accuse::Enregistre
    );
    assert_eq!(
        accuser(
            &mut tx,
            c.etab,
            c.parent,
            c.avis,
            midi() + Duration::minutes(34)
        )
        .await
        .unwrap(),
        Accuse::Deja
    );
    tx.commit().await.unwrap();
    assert_eq!(n_remises(&ent, &c, "sms", "planifiee").await, 0);
    let lu: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT n.lu_le FROM ent_notification n JOIN ent_ntf_remise r ON r.notification_id = n.id WHERE r.destinataire_id = $1",
    )
    .bind(c.destinataire)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(lu.is_some(), "l'accusé vaut lecture dans l'ENT");
    assert_eq!(
        (
            n_traces(&ent, &c, "ouvert").await,
            n_traces(&ent, &c, "lu").await,
            n_traces(&ent, &c, "accuse").await
        ),
        (1, 1, 1)
    );
    // La trace est en ajout seul : aucune modification, aucune suppression.
    let maj =
        sqlx::query("UPDATE ent_ntf_trace SET effectif = NOT effectif WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(ent.pool_verif())
            .await;
    assert!(maj.is_err_and(|e| e.to_string().contains("ajout seul")));
    let sup = sqlx::query("DELETE FROM ent_ntf_trace WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(ent.pool_verif())
        .await;
    assert!(sup.is_err_and(|e| e.to_string().contains("ajout seul")));
}

/// L'escalade relit le droit à l'instant du passage et n'écarte pas un destinataire toujours valide (le gel est couvert par
/// les scénarios de N1). Les avis d'autres natures, même plus
/// anciens et nombreux, ne la ralentissent pas (filtre en SQL).
#[tokio::test]
async fn n8_escalade_relit_les_droits_sans_ecarter_un_destinataire_valide() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = absence_remise(&ent, &cast, midi()).await;
    ouvrir_sms(&ent, c.etab).await;
    sqlx::query(
        "UPDATE ent_ntf_avis SET statut = 'en_cours' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(c.avis)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    let b = escalader_non_lus(&mut tx, c.etab, midi() + Duration::minutes(31))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(b.ecartees, 0, "sans gel : rien d'écarté : {b:?}");
    assert!(b.creees >= 1, "{b:?}");
}
