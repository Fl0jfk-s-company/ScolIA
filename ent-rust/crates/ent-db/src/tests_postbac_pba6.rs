//! Socle 51, lot PBA6 (calendrier d'alternance). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::postbac_pba1::ChangementStatut;
use crate::postbac_pba6::*;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};
use domain_eleve::StatutApprenant;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

async fn apprenant(ent: &PgEnt, etab: Uuid) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Alt{nom}"),
        prenom: "Noé".into(),
        ine: None,
        sexe: Some("M".into()),
        date_naissance: NaiveDate::from_ymd_opt(2006, 1, 9),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: None,
        mef: None,
        site: None,
        date_entree: Some(aujourdhui() - Duration::days(90)),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap()
    .id
}

#[tokio::test]
async fn calendrier_alternance_versions_exceptions_et_lieu_attendu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (coo, admin) = (cast.direction.user_id, cast.administratif.user_id);
    donner(&ent, etab, coo, &["apprentissage.calendrier"]).await;
    donner(&ent, etab, admin, &["eleves.scolarite.gerer"]).await;
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let groupe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,'Apprentis BTS 1')")
        .bind(groupe).bind(etab).bind(annee).bind(format!("APP{}", &groupe.simple().to_string()[..8]))
        .execute(ent.pool_verif()).await.unwrap();
    let e = apprenant(&ent, etab).await;
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut) VALUES (gen_random_uuid(),$1,$2,$3,$4,$5)")
        .bind(etab).bind(annee).bind(e).bind(groupe).bind(aujourdhui() - Duration::days(80))
        .execute(ent.pool_verif()).await.unwrap();
    // Un lundi de référence, dans le passé proche.
    let mut lundi = aujourdhui() - Duration::days(20);
    while lundi.format("%u").to_string() != "1" {
        lundi -= Duration::days(1);
    }
    let jours: Vec<(NaiveDate, String)> =
        rythme_en_semaines(lundi, lundi + Duration::days(27), 2, 2, true)
            .unwrap()
            .into_iter()
            .map(|(d, l)| (d, l.to_string()))
            .collect();
    // Droit : un parent ne crée pas de calendrier.
    assert!(matches!(
        ent.alternance_creer(
            etab,
            cast.parent_lea.user_id,
            "parent",
            groupe,
            annee,
            "x",
            &jours
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .alternance_creer(etab, coo, "direction", groupe, annee, "  ", &jours)
        .await
        .is_err());
    assert!(ent
        .alternance_creer(etab, coo, "direction", groupe, annee, "Rythme 2/2", &[])
        .await
        .is_err());
    let cal = ent
        .alternance_creer(etab, coo, "direction", groupe, annee, "Rythme 2/2", &jours)
        .await
        .unwrap();
    assert!(
        ent.alternance_creer(etab, coo, "direction", groupe, annee, "autre", &jours)
            .await
            .is_err(),
        "déjà un calendrier cette année"
    );
    // Taux : 10 jours en centre sur 20.
    let t = ent
        .alternance_taux_centre(etab, coo, "direction", cal, None)
        .await
        .unwrap();
    assert_eq!(
        (t.jours_centre, t.jours_total, t.sous_le_seuil),
        (10, 20, false)
    );
    assert!(
        ent.alternance_taux_centre(etab, coo, "direction", cal, Some(60.0))
            .await
            .unwrap()
            .sous_le_seuil
    );
    // Non publié : l'élève n'est pas apprenti, donc non concerné.
    assert_eq!(
        ent.alternance_lieu_a(etab, e, lundi).await.unwrap(),
        LieuAttendu::NonApprenti
    );
    // Apprenti depuis le début du calendrier.
    ent.statut_ouvrir(
        admin,
        "administratif",
        ChangementStatut {
            etablissement_id: etab,
            eleve_id: e,
            statut: StatutApprenant::Scolaire,
            date_effet: aujourdhui() - Duration::days(85),
            source: "inscription".into(),
            source_ref: None,
            motif: None,
        },
    )
    .await
    .unwrap();
    ent.statut_changer(
        admin,
        "administratif",
        ChangementStatut {
            etablissement_id: etab,
            eleve_id: e,
            statut: StatutApprenant::Apprenti,
            date_effet: lundi - Duration::days(7),
            source: "contrat".into(),
            source_ref: None,
            motif: None,
        },
    )
    .await
    .unwrap();
    // Calendrier encore en préparation : pas de calendrier publié.
    assert_eq!(
        ent.alternance_lieu_a(etab, e, lundi).await.unwrap(),
        LieuAttendu::SansCalendrier
    );
    ent.alternance_publier(etab, coo, "direction", cal)
        .await
        .unwrap();
    assert!(ent
        .alternance_publier(etab, coo, "direction", cal)
        .await
        .is_err());
    assert_eq!(
        ent.alternance_lieu_a(etab, e, lundi).await.unwrap(),
        LieuAttendu::Centre
    );
    let entreprise = lundi + Duration::days(14);
    assert_eq!(
        ent.alternance_lieu_a(etab, e, entreprise).await.unwrap(),
        LieuAttendu::Entreprise
    );
    assert!(!ent
        .alternance_lieu_a(etab, e, entreprise)
        .await
        .unwrap()
        .attendu_en_centre());
    // Week-end : pas de ligne, donc sans calendrier (attendu par défaut).
    assert_eq!(
        ent.alternance_lieu_a(etab, e, lundi + Duration::days(5))
            .await
            .unwrap(),
        LieuAttendu::SansCalendrier
    );
    // Figé après publication (base et service).
    assert!(ent
        .alternance_ecrire(etab, coo, "direction", cal, &jours[..1])
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_alternance_jour WHERE calendrier_id = $1")
            .bind(cal)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_alternance_calendrier SET libelle = 'x' WHERE id = $1")
            .bind(cal)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Exception individuelle : motif obligatoire, prioritaire sur le calendrier.
    assert!(ent
        .alternance_exception(etab, coo, "direction", e, entreprise, "centre", " ")
        .await
        .is_err());
    ent.alternance_exception(
        etab,
        coo,
        "direction",
        e,
        entreprise,
        "centre",
        "entreprise fermée cette semaine",
    )
    .await
    .unwrap();
    assert_eq!(
        ent.alternance_lieu_a(etab, e, entreprise).await.unwrap(),
        LieuAttendu::Centre
    );
    // Nouvelle version : copie, corrigée, publiée ; la plus récente l'emporte.
    let v2 = ent
        .alternance_nouvelle_version(etab, coo, "direction", cal)
        .await
        .unwrap();
    assert!(
        ent.alternance_nouvelle_version(etab, coo, "direction", cal)
            .await
            .is_err(),
        "une version en préparation à la fois"
    );
    ent.alternance_ecrire(etab, coo, "direction", v2, &[(lundi, "entreprise".into())])
        .await
        .unwrap();
    assert_eq!(
        ent.alternance_lieu_a(etab, e, lundi).await.unwrap(),
        LieuAttendu::Centre,
        "v1 reste en vigueur tant que v2 n'est pas publiée"
    );
    ent.alternance_publier(etab, coo, "direction", v2)
        .await
        .unwrap();
    assert_eq!(
        ent.alternance_lieu_a(etab, e, lundi).await.unwrap(),
        LieuAttendu::Entreprise
    );
    let (c2, j2) = ent
        .alternance_lire(etab, coo, "direction", v2)
        .await
        .unwrap();
    assert_eq!((c2.version, c2.publie, j2.len()), (2, true, 20));
    // Calendrier de l'apprenti connecté : son compte est rattaché à l'élève ; un autre compte ne voit rien.
    let compte = cast.cpe.user_id;
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(etab)
    .bind(e)
    .bind(compte)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mien = ent
        .mon_calendrier_alternance(etab, compte, lundi, lundi + Duration::days(6))
        .await
        .unwrap();
    assert!(
        mien.contains(&(lundi, "entreprise".to_string())),
        "{mien:?}"
    );
    assert!(ent
        .mon_calendrier_alternance(etab, Uuid::new_v4(), lundi, lundi + Duration::days(6))
        .await
        .unwrap()
        .is_empty());
    assert!(
        ent.mon_calendrier_alternance(etab, compte, lundi, lundi + Duration::days(200))
            .await
            .is_err(),
        "période trop longue"
    );
    // Un statut devenu « apprenti sans contrat » ne suit plus le calendrier.
    ent.statut_changer(
        admin,
        "administratif",
        ChangementStatut {
            etablissement_id: etab,
            eleve_id: e,
            statut: StatutApprenant::ApprentiSansContrat,
            date_effet: aujourdhui() + Duration::days(1),
            source: "rupture".into(),
            source_ref: None,
            motif: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.alternance_lieu_a(etab, e, aujourdhui() + Duration::days(2))
            .await
            .unwrap(),
        LieuAttendu::NonApprenti
    );
}
