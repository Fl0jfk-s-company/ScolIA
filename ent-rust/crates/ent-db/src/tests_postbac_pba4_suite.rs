//! Socle 51, PBA4 suite et PBA-271 (base locale de labo) : liste à l'université, attestation, concours, masse et événements.

use super::*;
use crate::postbac_pba1::*;
use crate::postbac_pba2::NouvelleUnite;
use crate::postbac_pba4::*;
use crate::postbac_pba4_suite::*;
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

async fn etudiant(ent: &PgEnt, etab: Uuid) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Suite{nom}"),
        prenom: "Léa".into(),
        ine: None,
        sexe: Some("F".into()),
        date_naissance: NaiveDate::from_ymd_opt(2007, 3, 2),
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
async fn attestation_concours_et_droits() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    donner(&ent, etab, dir, &["postbac.unites", "postbac.cpge"]).await;
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let unite = ent
        .unite_creer(
            etab,
            dir,
            "direction",
            &NouvelleUnite {
                nature: "cpge".into(),
                code: format!(
                    "SU{}",
                    &Uuid::new_v4().simple().to_string()[..8].to_uppercase()
                ),
                libelle: "MPSI".into(),
                formation_code: None,
                modele: None,
                cfa_partenaire_id: None,
                numero_declaration_activite: None,
                du: aujourdhui() - Duration::days(60),
            },
        )
        .await
        .unwrap();
    let conv = ent
        .cpge_convention_enregistrer(
            etab,
            dir,
            "direction",
            &NouvelleConvention {
                unite_id: unite,
                universite_libelle: "Université de Rouen".into(),
                universite_uai: None,
                du: aujourdhui() - Duration::days(30),
                au: None,
                objet_id: None,
            },
        )
        .await
        .unwrap();
    let e = etudiant(&ent, etab).await;
    // Sans inscription ni trinôme : ni attestation ni concours.
    assert!(ent
        .cpge_attestation_delivrer(etab, dir, "direction", e, annee, aujourdhui())
        .await
        .is_err());
    let d = DeclarationConcours {
        annee_id: annee,
        concours: "Centrale".into(),
        ecole: String::new(),
        resultat: "admissible".into(),
    };
    assert!(ent
        .cpge_concours_declarer(etab, dir, "direction", e, &d)
        .await
        .is_err());
    ent.cpge_inscription_declarer(
        etab,
        dir,
        "direction",
        &DeclarationInscription {
            eleve_id: e,
            annee_id: annee,
            convention_id: conv,
            inscrit_le: Some(aujourdhui()),
            numero_etudiant: None,
            attestation_cvec_objet_id: None,
        },
    )
    .await
    .unwrap();
    let a1 = ent
        .cpge_attestation_delivrer(etab, dir, "direction", e, annee, aujourdhui())
        .await
        .unwrap();
    let a2 = ent
        .cpge_attestation_delivrer(etab, dir, "direction", e, annee, aujourdhui())
        .await
        .unwrap();
    assert_eq!((a1.version, a2.version), (1, 2));
    assert_eq!(
        a1.universite_libelle.as_deref(),
        Some("Université de Rouen")
    );
    assert!(ent
        .cpge_attestation_pdf(etab, dir, "direction", a1.id)
        .await
        .unwrap()
        .starts_with(b"%PDF"));
    assert!(ent
        .cpge_attestation_pdf(etab, parent, "parent", a1.id)
        .await
        .is_err());
    assert_eq!(
        ent.cpge_concours_declarer(etab, dir, "direction", e, &d)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.cpge_concours_declarer(etab, dir, "direction", e, &d)
            .await
            .unwrap(),
        2
    );
    let courants = ent
        .cpge_concours_annee(etab, dir, "direction", annee)
        .await
        .unwrap();
    assert_eq!(
        courants.iter().filter(|r| r.eleve_id == e).count(),
        1,
        "seule la dernière version"
    );
    assert!(ent
        .cpge_concours_annee(etab, parent, "parent", annee)
        .await
        .is_err());
}

#[tokio::test]
async fn statut_en_masse_apercu_puis_confirmation_et_evenements() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    donner(&ent, etab, dir, &["eleves.scolarite.gerer"]).await;
    let (e1, e2) = (etudiant(&ent, etab).await, etudiant(&ent, etab).await);
    let d = DemandeMasse {
        etablissement_id: etab,
        eleve_ids: vec![e1, e2],
        groupe_id: None,
        statut: StatutApprenant::Etudiant,
        date_effet: aujourdhui() - Duration::days(5),
        source: "decision".into(),
        motif: None,
    };
    assert!(ent.statut_masse_apercu(parent, "parent", &d).await.is_err());
    let a = ent.statut_masse_apercu(dir, "direction", &d).await.unwrap();
    assert_eq!(a.lignes.iter().filter(|l| l.action == "ouvrir").count(), 2);
    assert!(
        ent.statut_masse_appliquer(dir, "direction", &d, "0000")
            .await
            .is_err(),
        "empreinte périmée"
    );
    assert_eq!(
        ent.statut_masse_appliquer(dir, "direction", &d, &a.empreinte)
            .await
            .unwrap(),
        2
    );
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_metier_event WHERE eleve_id = $1 AND type = 'eleve.statut_ouvert'")
        .bind(e1)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 1);
    // Rejouer : « déjà en cours », rien n'est modifié et l'empreinte a changé.
    assert!(ent
        .statut_masse_appliquer(dir, "direction", &d, &a.empreinte)
        .await
        .is_err());
}
