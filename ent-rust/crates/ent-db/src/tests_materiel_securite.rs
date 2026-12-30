//! Socle 44, lot RM7 (migration 7484) : registre de sécurité, vérifications, prescriptions, commission, exercices, dangers
//! graves et imminents, rappels. Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local
//! et **en échec en CI**.

use crate::materiel_securite::{regles, KIND_ECHEANCE};
use crate::service::PgEnt;
use crate::tests_voyages_v0d::cadre;
use chrono::{Duration, NaiveDate};
use ent_auth::Role;
use ent_types::materiel_securite::*;

async fn compter(ent: &PgEnt, etab: uuid::Uuid) -> i64 {
    let mut t = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = $2",
    )
    .bind(etab)
    .bind(KIND_ECHEANCE)
    .fetch_one(&mut *t)
    .await
    .unwrap();
    t.commit().await.unwrap();
    n
}

#[test]
fn periodicites_et_etats() {
    // Article GE 4, type R : avec ou sans locaux à sommeil.
    assert_eq!(regles::commission_mois(Some(4), false), Some(60));
    assert_eq!(regles::commission_mois(Some(2), true), Some(24));
    assert_eq!(regles::commission_mois(Some(2), false), Some(36));
    assert_eq!(regles::commission_mois(Some(5), true), None);
    assert_eq!(regles::commission_mois(None, true), None);
    let j = NaiveDate::from_ymd_opt(2026, 9, 10).unwrap();
    assert_eq!(
        regles::etat_echeance(j - Duration::days(1), j, 30),
        "depasse"
    );
    assert_eq!(regles::etat_echeance(j, j, 30), "proche");
    assert_eq!(
        regles::etat_echeance(j + Duration::days(31), j, 30),
        "a_jour"
    );
}

#[tokio::test]
async fn verifications_prescriptions_et_rappels() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let parent = c.a(c.parent, Role::Parent);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();

    let saisie = SecuControleSaisieDto {
        type_controle: "extincteurs".into(),
        libelle: "Extincteurs du bâtiment A".into(),
        batiment_id: None,
        periodicite_mois: None,
        organisme_requis: None,
        commandee_par: "etablissement".into(),
        derniere_le: Some(jour - Duration::days(500)),
        prochaine_le: None,
    };
    assert!(c
        .ent
        .securite_controle_creer(&prof, saisie.clone())
        .await
        .is_err());
    assert!(c.ent.securite_registre(&parent).await.is_err());
    let k = c.ent.securite_controle_creer(&dir, saisie).await.unwrap();
    assert_eq!((k.periodicite_mois, k.etat.as_str()), (12, "depasse"));

    // Rappels : un avis par échéance et par palier, rejouables.
    assert!(c.ent.securite_rappels_a(c.etab, jour).await.unwrap() >= 1);
    let n = compter(&c.ent, c.etab).await;
    assert!(n >= 1);
    c.ent.securite_rappels_a(c.etab, jour).await.unwrap();
    assert_eq!(compter(&c.ent, c.etab).await, n);

    // Vérification : pas dans le futur ; l'échéance est recalculée.
    let v = |le| SecuVerificationSaisieDto {
        realisee_le: le,
        organisme: Some("Organisme X".into()),
        resultat: "observations".into(),
        rapport_ref: None,
    };
    assert!(c
        .ent
        .securite_verifier(&dir, k.id, v(jour + Duration::days(1)))
        .await
        .is_err());
    let ver = c.ent.securite_verifier(&dir, k.id, v(jour)).await.unwrap();
    let k2 = &c.ent.securite_controles(&dir).await.unwrap()[0];
    assert_eq!(
        (k2.etat.as_str(), k2.prochaine_le),
        ("a_jour", ver.prochaine_le)
    );
    // Modification avec version périmée : refusée.
    let modif = SecuControleModifDto {
        version: k.version,
        periodicite_mois: 12,
        prochaine_le: ver.prochaine_le,
        commandee_par: "collectivite".into(),
        suivi: Some("Collectivité relancée".into()),
        actif: true,
    };
    assert!(c
        .ent
        .securite_controle_modifier(&dir, k.id, modif)
        .await
        .is_err());

    // Prescription : le responsable la voit et la lève ; une seule fois.
    let p = c
        .ent
        .securite_prescription_creer(
            &dir,
            SecuPrescriptionSaisieDto {
                libelle: "Remplacer un extincteur".into(),
                responsable_user_id: c.prof,
                echeance: jour - Duration::days(1),
                verification_id: Some(ver.id),
                commission_id: None,
            },
        )
        .await
        .unwrap();
    assert!(p.en_retard && p.origine.is_some());
    assert_eq!(c.ent.securite_prescriptions(&prof).await.unwrap().len(), 1);
    assert!(c
        .ent
        .securite_prescriptions(&c.a(c.prof2, Role::Prof))
        .await
        .unwrap()
        .is_empty());
    let levee = SecuLeveeDto {
        justificatif: "Facture 12".into(),
    };
    assert!(c
        .ent
        .securite_prescription_lever(&c.a(c.prof2, Role::Prof), p.id, levee.clone())
        .await
        .is_err());
    assert!(c
        .ent
        .securite_prescription_lever(&prof, p.id, levee.clone())
        .await
        .unwrap()
        .levee_le
        .is_some());
    assert!(c
        .ent
        .securite_prescription_lever(&dir, p.id, levee)
        .await
        .is_err());
}

#[tokio::test]
async fn registre_commission_exercices_et_dangers() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();

    c.ent
        .securite_regler(
            &dir,
            SecuReglageDto {
                categorie_erp: Some(3),
                hebergement: false,
                commission_mois: None,
                exercices_par_an: 3,
                rappel_jours: 30,
            },
        )
        .await
        .unwrap();
    c.ent
        .securite_commission_creer(
            &dir,
            SecuCommissionSaisieDto {
                passee_le: jour,
                type_visite: "periodique".into(),
                avis: "favorable".into(),
                pv_ref: None,
            },
        )
        .await
        .unwrap();
    let entree = |rubrique: &str, entreprise: Option<&str>| SecuEntreeSaisieDto {
        rubrique: rubrique.into(),
        date: jour,
        libelle: "Écriture".into(),
        detail: None,
        entreprise: entreprise.map(Into::into),
    };
    assert!(c
        .ent
        .securite_entree_creer(&dir, entree("travaux", None))
        .await
        .is_err());
    c.ent
        .securite_entree_creer(&dir, entree("travaux", Some("Entreprise")))
        .await
        .unwrap();
    let ex = c
        .ent
        .securite_entree_creer(&dir, entree("exercice", None))
        .await
        .unwrap();
    let t = c.ent.securite_tableau(&dir).await.unwrap();
    assert_eq!(t.commission_prochaine, Some(regles::plus_mois(jour, 36)));
    assert_eq!(t.exercices.as_ref().map(|e| e.faits), Some(1));
    c.ent
        .securite_entree_annuler(
            &dir,
            ex.id,
            SecuAnnulationDto {
                motif: "erreur".into(),
            },
        )
        .await
        .unwrap();
    let r = c.ent.securite_registre(&dir).await.unwrap();
    assert!(r.exercices.is_empty());
    assert_eq!(r.entrees.len(), 2);

    // Danger grave et imminent : tout le personnel inscrit, seuls les gestionnaires lisent.
    let d = c
        .ent
        .securite_dgi_signaler(
            &prof,
            SecuDgiSaisieDto {
                lieu: "Labo".into(),
                description: "Odeur de gaz".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(d.numero, 1);
    assert!(c.ent.securite_dgi(&prof).await.is_err());
    c.ent
        .securite_dgi_suivre(
            &dir,
            d.id,
            SecuDgiSuiviDto {
                mesures: "Gaz coupé".into(),
                clore: true,
            },
        )
        .await
        .unwrap();
    assert!(c.ent.securite_dgi(&dir).await.unwrap()[0].clos_le.is_some());
    assert!(c
        .ent
        .securite_dgi_suivre(
            &dir,
            d.id,
            SecuDgiSuiviDto {
                mesures: "x".into(),
                clore: false
            }
        )
        .await
        .is_err());
}
