//! Sorties de groupe de l'internat : avis aux familles, à la direction et à l'organisateur, rappels, relance et
//! préparation par les professeurs. Base locale de test, instants fixes.

use super::tests_internat_i2::{banc, est_interdit, Banc, CPE, DIR};
use super::tests_internat_i3::parent;
use super::tests_internat_i4::{brouillon, h, repondre, saisie_groupe, soumettre, t0, PROF};
use super::tests_internat_i4_passe2::distribuer;
use ent_types::internat_vie::*;
use uuid::Uuid;

async fn avis(b: &Banc, kind: &str, user: Uuid) -> i64 {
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
async fn sorties_avis_familles_direction_refus_relance_et_veille() {
    let Some(b) = banc().await else { return };
    let (p0, _) = parent(&b, b.a[0], true).await;
    let (p1, _) = parent(&b, b.a[1], true).await;
    let d = brouillon(&b, vec![b.prof], vec![b.a[0], b.a[1]]).await;
    soumettre(&b, d.id).await;
    distribuer(&b).await;
    assert_eq!(
        avis(&b, "internat_sortie_accord", p0).await,
        1,
        "les parents sont prévenus dès la soumission"
    );
    assert_eq!(avis(&b, "internat_sortie_accord", p1).await, 1);
    assert_eq!(
        avis(&b, "internat_sortie_a_decider", b.dir).await,
        1,
        "la direction est prévenue"
    );

    repondre(&b, p0, d.id, b.a[0], false).await.unwrap();
    distribuer(&b).await;
    assert_eq!(
        avis(&b, "internat_sortie_refus", b.cpe).await,
        1,
        "l'organisateur est prévenu d'un refus"
    );

    // Relance : une seule fois par jour, et seulement les familles sans réponse.
    let relance = |cible: &str| RelanceSortieDto {
        cible: cible.into(),
    };
    let r = b
        .ent
        .relancer_sortie_groupe_a(b.etab, b.cpe, CPE, d.id, &relance("familles"), h(3))
        .await
        .unwrap();
    assert_eq!((r.destinataires, r.deja_relances), (1, 0));
    let r = b
        .ent
        .relancer_sortie_groupe_a(b.etab, b.cpe, CPE, d.id, &relance("familles"), h(4))
        .await
        .unwrap();
    assert_eq!((r.destinataires, r.deja_relances), (0, 1));
    let r = b
        .ent
        .relancer_sortie_groupe_a(b.etab, b.cpe, CPE, d.id, &relance("direction"), h(3))
        .await
        .unwrap();
    assert!(r.destinataires >= 1);
    assert_eq!(
        avis(&b, "internat_sortie_relance", p0).await,
        0,
        "le refus n'est pas relancé"
    );
    assert!(est_interdit(
        &b.ent
            .relancer_sortie_groupe_a(b.etab, p0, "parent", d.id, &relance("familles"), h(3))
            .await
    ));

    // Rappel à J-2 puis point la veille à midi (jeudi 16 à 14 h : mardi 14 à 15 h, puis mercredi 15 à 13 h).
    let j2 = super::tests_internat_i3::paris(super::tests_internat_i3::avril(14), 15, 0);
    b.ent.sorties_groupe_rappels_a(b.etab, j2).await.unwrap();
    b.ent.sorties_groupe_rappels_a(b.etab, j2).await.unwrap();
    assert_eq!(avis(&b, "internat_sortie_rappel", p1).await, 1);
    assert_eq!(avis(&b, "internat_sortie_rappel", p0).await, 0);
    assert_eq!(avis(&b, "internat_sortie_veille", b.cpe).await, 0);
    let veille = super::tests_internat_i3::paris(super::tests_internat_i3::avril(15), 13, 0);
    b.ent
        .sorties_groupe_rappels_a(b.etab, veille)
        .await
        .unwrap();
    assert_eq!(avis(&b, "internat_sortie_veille", b.cpe).await, 1);

    // Annulation : les familles encore concernées sont prévenues.
    b.ent
        .annuler_sortie_groupe_a(
            b.etab,
            b.cpe,
            CPE,
            d.id,
            &AnnulationGroupeDto {
                motif_code: "meteo".into(),
            },
            h(5),
        )
        .await
        .unwrap();
    distribuer(&b).await;
    assert_eq!(avis(&b, "internat_sortie_annulee", p1).await, 1);
}

#[tokio::test]
async fn sortie_remise_a_decider_et_eleve_retire_sont_signales() {
    let Some(b) = banc().await else { return };
    let (p0, _) = parent(&b, b.a[0], true).await;
    let (p1, _) = parent(&b, b.a[1], true).await;
    let d = brouillon(&b, vec![b.prof], vec![b.a[0]]).await;
    soumettre(&b, d.id).await;
    let oui = DecisionGroupeDto {
        accepte: true,
        motif_code: None,
    };
    b.ent
        .decider_sortie_groupe_a(b.etab, b.dir, DIR, d.id, &oui, h(2))
        .await
        .unwrap();
    distribuer(&b).await;
    let avant = avis(&b, "internat_sortie_a_decider", b.dir).await;
    let ajout = ElevesAjoutDto {
        eleves: vec![b.a[1]],
    };
    b.ent
        .inviter_eleves_groupe_a(b.etab, b.cpe, CPE, d.id, &ajout, h(3))
        .await
        .unwrap();
    distribuer(&b).await;
    assert_eq!(
        avis(&b, "internat_sortie_a_decider", b.dir).await,
        avant + 1,
        "la direction doit décider de nouveau"
    );
    b.ent
        .retirer_eleve_groupe_a(b.etab, b.cpe, CPE, d.id, b.a[1], h(4))
        .await
        .unwrap();
    distribuer(&b).await;
    assert_eq!(avis(&b, "internat_sortie_retrait", p1).await, 1);
    assert_eq!(
        avis(&b, "internat_sortie_retrait", p0).await,
        0,
        "les autres familles ne reçoivent rien"
    );
}

#[tokio::test]
async fn sorties_preparees_par_un_professeur_si_l_etablissement_l_autorise() {
    let Some(b) = banc().await else { return };
    let saisie = saisie_groupe(vec![b.prof], vec![b.a[0]]);
    let creer = || {
        b.ent
            .creer_sortie_groupe_a(b.etab, b.prof, PROF, &saisie, t0())
    };
    assert!(est_interdit(&creer().await), "fermé par défaut");
    let prep = b
        .ent
        .preparation_sortie_groupe_a(b.etab, b.prof, PROF, t0())
        .await
        .unwrap();
    assert!(!prep.peut_preparer && prep.internes.is_empty());
    assert!(est_interdit(
        &b.ent
            .regler_sorties_professeurs_a(b.etab, b.prof, PROF, true)
            .await
    ));
    b.ent
        .regler_sorties_professeurs_a(b.etab, b.cpe, CPE, true)
        .await
        .unwrap();
    let prep = b
        .ent
        .preparation_sortie_groupe_a(b.etab, b.prof, PROF, t0())
        .await
        .unwrap();
    assert!(
        prep.peut_preparer
            && !prep.peut_regler
            && prep.internes.iter().any(|i| i.eleve_id == b.a[0])
    );
    let d = creer().await.unwrap();
    assert!(b
        .ent
        .sortie_groupe_a(b.etab, b.prof, PROF, d.id, t0())
        .await
        .is_ok());
    let liste = b
        .ent
        .lister_sorties_groupe_a(
            b.etab,
            b.prof,
            PROF,
            super::tests_internat_i3::avril(1),
            super::tests_internat_i3::avril(30),
            t0(),
        )
        .await
        .unwrap();
    assert!(liste.iter().any(|x| x.id == d.id));
    // Un professeur ne gère pas la sortie d'un autre, et ne la décide jamais.
    let autre = brouillon(&b, vec![b.cpe], vec![b.a[1]]).await;
    assert!(est_interdit(
        &b.ent
            .soumettre_sortie_groupe_a(b.etab, b.prof, PROF, autre.id, h(1))
            .await
    ));
    b.ent
        .soumettre_sortie_groupe_a(b.etab, b.prof, PROF, d.id, h(1))
        .await
        .unwrap();
    let decision = DecisionGroupeDto {
        accepte: true,
        motif_code: None,
    };
    assert!(b
        .ent
        .decider_sortie_groupe_a(b.etab, b.prof, PROF, d.id, &decision, h(2))
        .await
        .is_err());
    let _ = DIR;
}
