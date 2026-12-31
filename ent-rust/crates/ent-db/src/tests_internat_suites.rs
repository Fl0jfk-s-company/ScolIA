//! Socle 41 : suites de l'internat (astreinte avec accusé, avis d'absence). Instants fixes, un établissement par test.

use crate::tests_internat_i2::{banc, soir, CPE, DIR};
use crate::tests_internat_i3::{avril, parent, paris};
use crate::tests_internat_i4_passe2::distribuer;
use ent_types::internat_sorties::AbsenceAnnonceDto;
use uuid::Uuid;

async fn nb_avis(b: &crate::tests_internat_i2::Banc, kind: &str, user: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = $2 AND destinataire_user_id = $3",
    )
    .bind(b.etab)
    .bind(kind)
    .bind(user)
    .fetch_one(b.ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn l_astreinte_bascule_sans_accuse_et_l_accuse_arrete_la_bascule() {
    let Some(b) = banc().await else { return };
    b.ent
        .astreinte_declarer_a(
            b.etab,
            b.cpe,
            CPE,
            &crate::internat_encadrement::AstreinteSaisie {
                du: avril(1),
                au: avril(30),
                chaine: vec![b.cpe, b.dir],
            },
        )
        .await
        .unwrap();
    let source = Uuid::new_v4();
    let t0 = paris(avril(14), 22, 0);
    let mut tx = crate::tenant_tx::TenantTx::begin(b.ent.pool(), b.etab)
        .await
        .unwrap();
    crate::internat_astreinte::declencher_tx(&mut tx, b.etab, source, "alerte", t0)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(nb_avis(&b, "internat_astreinte_1", b.cpe).await, 1);
    let apres = |m: i64| t0 + chrono::Duration::minutes(m);
    assert_eq!(
        b.ent.astreinte_relancer_a(b.etab, apres(9)).await.unwrap(),
        0
    );
    assert_eq!(
        b.ent.astreinte_relancer_a(b.etab, apres(11)).await.unwrap(),
        1
    );
    assert_eq!(nb_avis(&b, "internat_astreinte_2", b.dir).await, 1);

    assert!(
        b.ent
            .astreinte_accuser_a(b.etab, b.prof, "prof", source, apres(12))
            .await
            .is_err(),
        "hors chaîne"
    );
    b.ent
        .astreinte_accuser_a(b.etab, b.dir, DIR, source, apres(12))
        .await
        .unwrap();
    assert_eq!(
        b.ent.astreinte_relancer_a(b.etab, apres(60)).await.unwrap(),
        0
    );
    assert_eq!(
        nb_avis(&b, "internat_astreinte_sans_reponse", b.dir).await,
        0
    );
    let l = b
        .ent
        .astreinte_alertes_a(b.etab, b.dir, DIR, apres(13))
        .await
        .unwrap();
    assert!(l.len() == 2 && l.iter().all(|a| a.accusee_le.is_some()));
}

#[tokio::test]
async fn sans_reponse_au_dernier_niveau_les_responsables_sont_prevenus() {
    let Some(b) = banc().await else { return };
    b.ent
        .astreinte_declarer_a(
            b.etab,
            b.cpe,
            CPE,
            &crate::internat_encadrement::AstreinteSaisie {
                du: avril(1),
                au: avril(30),
                chaine: vec![b.cpe, b.dir],
            },
        )
        .await
        .unwrap();
    let t0 = paris(avril(14), 22, 0);
    let mut tx = crate::tenant_tx::TenantTx::begin(b.ent.pool(), b.etab)
        .await
        .unwrap();
    crate::internat_astreinte::declencher_tx(&mut tx, b.etab, Uuid::new_v4(), "cas", t0)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    b.ent
        .astreinte_relancer_a(b.etab, t0 + chrono::Duration::minutes(11))
        .await
        .unwrap();
    b.ent
        .astreinte_relancer_a(b.etab, t0 + chrono::Duration::minutes(22))
        .await
        .unwrap();
    assert_eq!(
        nb_avis(&b, "internat_astreinte_sans_reponse", b.dir).await,
        1
    );
}

#[tokio::test]
async fn une_nuit_sans_chaine_complete_est_signalee_une_fois() {
    let Some(b) = banc().await else { return };
    // Nuit du samedi 28 mars : des internes sont attendus, aucune astreinte déclarée.
    assert!(
        !b.ent
            .astreinte_manquante_a(b.etab, crate::tests_internat_i2::utc(2026, 3, 28, 14, 0))
            .await
            .unwrap(),
        "avant l'ouverture"
    );
    assert!(b.ent.astreinte_manquante_a(b.etab, soir(0)).await.unwrap());
    assert!(
        !b.ent.astreinte_manquante_a(b.etab, soir(1)).await.unwrap(),
        "une fois par nuit"
    );
}

#[tokio::test]
async fn une_absence_annoncee_est_signalee_a_tous_les_titulaires_sauf_l_auteur() {
    let Some(b) = banc().await else { return };
    let (auteur, personne) = parent(&b, b.a[0], true).await;
    let (autre, _) = parent(&b, b.a[0], true).await;
    b.ent
        .annoncer_absence_a(
            b.etab,
            auteur,
            "parent",
            &AbsenceAnnonceDto {
                eleve_id: b.a[0],
                du_nuit: avril(16),
                au_nuit: avril(16),
                recupere_par_personne_id: Some(personne),
                retour_prevu: None,
                regularisation: false,
                motif_texte: None,
            },
            paris(avril(14), 9, 0),
        )
        .await
        .unwrap();
    distribuer(&b).await;
    assert_eq!(nb_avis(&b, "internat_absence_annoncee", autre).await, 1);
    assert_eq!(nb_avis(&b, "internat_absence_annoncee", auteur).await, 0);
}

#[tokio::test]
async fn le_recap_hebdomadaire_part_une_fois_le_jour_du_bilan() {
    let Some(b) = banc().await else { return };
    let (auteur, _) = parent(&b, b.a[0], true).await;
    sqlx::query(
        "INSERT INTO ent_internat_permission (id, etablissement_id, eleve_id, nuit, jusqu_a, objet, accordee_par_user_id)
         VALUES ($1,$2,$3,$4,'22:00','entraînement',$5)",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(b.a[0])
    .bind(avril(21))
    .bind(b.cpe)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    // Une sortie de groupe refusée par la famille n'est pas annoncée.
    parent(&b, b.a[1], true).await;
    let groupe = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_internat_sortie_groupe (id, etablissement_id, titre, lieu, debut, fin, statut, cree_par_user_id, decide_par_user_id, decide_le)
         VALUES ($1,$2,'piscine','ville',$3,$4,'acceptee',$5,$5,$6)",
    )
    .bind(groupe)
    .bind(b.etab)
    .bind(paris(avril(22), 18, 0))
    .bind(paris(avril(22), 20, 0))
    .bind(b.cpe)
    .bind(paris(avril(15), 9, 0))
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_internat_sortie_groupe_participant (id, etablissement_id, sortie_groupe_id, eleve_id, etat, motif_code, reponse_qualite, reponse_user_id, reponse_le)
         VALUES ($1,$2,$3,$4,'refuse','refus_famille','titulaire',$5,now())",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(groupe)
    .bind(b.a[1])
    .bind(b.cpe)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    // Jeudi 16 avril : avant 17 h rien, puis un seul avis même si la tâche repasse.
    let jeudi = |h| paris(avril(16), h, 0);
    assert_eq!(b.ent.internat_recap_familles_a(b.etab, jeudi(12)).await.unwrap(), 0);
    assert_eq!(b.ent.internat_recap_familles_a(b.etab, jeudi(18)).await.unwrap(), 1);
    b.ent.internat_recap_familles_a(b.etab, jeudi(19)).await.unwrap();
    assert_eq!(nb_avis(&b, "internat.recap_hebdomadaire", auteur).await, 1);
}
