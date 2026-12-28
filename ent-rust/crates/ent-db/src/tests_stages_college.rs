//! Socle 39, lot ST8 : paquet 3e, rapport et oral, convention signée ailleurs (R-SG18), immersion d'un élève
//! extérieur. Contre la base locale de labo ; sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::ref_commun::Acteur;
use crate::tests_inscriptions_i3_i4::pdf_simple;
use crate::tests_stages_st1b::*;
use base64::Engine;
use ent_types::stages_college::*;
use uuid::Uuid;

fn b64(octets: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(octets)
}

/// Un PDF différent à chaque appel (l'import refuse deux fois le même fichier).
fn pdf_unique() -> Vec<u8> {
    let mut p = pdf_simple();
    p.extend_from_slice(format!("% {}\n", Uuid::new_v4()).as_bytes());
    p
}

async fn public_eleve(pool: &sqlx::PgPool, etab: Uuid, periode: Uuid, eleve: Uuid) {
    sqlx::query(
        "INSERT INTO ent_stage_periode_public (id, etablissement_id, periode_id, eleve_id) VALUES ($1,$2,$3,$4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(periode)
    .bind(eleve)
    .execute(pool)
    .await
    .unwrap();
}

fn acteur<'a>(etab: Uuid, user: Uuid, role: &'a str) -> Acteur<'a> {
    Acteur {
        etablissement_id: etab,
        user_id: user,
        role,
    }
}

#[tokio::test]
async fn st8_paquet_ouverture_en_lot_suivi_et_relances() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    let prof = acteur(etab, cast.prof.user_id, "prof");
    let parent = acteur(etab, cast.parent_lea.user_id, "parent");
    let dec = decor(&ent, &cast, &pool, true).await;
    public_eleve(&pool, etab, dec.periode, cast.eleve_lea_id).await;
    public_eleve(&pool, etab, dec.periode, cast.eleve_tom_id).await;

    // Rôles refusés : la famille ne voit pas le suivi, le professeur n'ouvre pas de dossiers.
    assert!(matches!(
        ent.paquet_stage_for_actor(&parent, dec.periode).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.ouvrir_paquet_stage_for_actor(&prof, dec.periode).await,
        Err(EntDbError::Forbidden)
    ));

    let p = ent.paquet_stage_for_actor(&adm, dec.periode).await.unwrap();
    assert_eq!(p.lignes.len(), 2);
    assert!(p.lignes.iter().all(|l| l.situation == "sans_dossier"));

    let o = ent
        .ouvrir_paquet_stage_for_actor(&adm, dec.periode)
        .await
        .unwrap();
    assert_eq!((o.ouverts, o.deja_ouverts), (2, 0));
    let o = ent
        .ouvrir_paquet_stage_for_actor(&adm, dec.periode)
        .await
        .unwrap();
    assert_eq!((o.ouverts, o.deja_ouverts), (0, 2));
    let p = ent.paquet_stage_for_actor(&adm, dec.periode).await.unwrap();
    assert!(p
        .lignes
        .iter()
        .all(|l| l.situation == "sans_lieu" && l.stages.len() == 1));

    let r = ent
        .relancer_paquet_stage_for_actor(&adm, dec.periode)
        .await
        .unwrap();
    assert_eq!(r.relancees as usize + r.sans_adresse.len(), 2);
    let encore = ent
        .relancer_paquet_stage_for_actor(&adm, dec.periode)
        .await
        .unwrap();
    assert_eq!(encore.relancees, 0);
    assert_eq!(encore.deja_relancees, r.relancees);
}

#[tokio::test]
async fn st8_convention_importee_signee_seulement_quand_toutes_les_signatures_sont_constatees() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    let prof = acteur(etab, cast.prof.user_id, "prof");
    let dec = decor(&ent, &cast, &pool, true).await;
    public_eleve(&pool, etab, dec.periode, cast.eleve_lea_id).await;

    let corps = |fichiers: Vec<FichierImportBody>| ImporterConventionsBody {
        source: "plateforme_nationale".into(),
        periode_id: Some(dec.periode),
        fichiers,
    };
    let fichier = FichierImportBody {
        nom_fichier: "convention.pdf".into(),
        fichier_base64: b64(&pdf_unique()),
    };
    assert!(matches!(
        ent.importer_conventions_stage_for_actor(&prof, corps(vec![fichier.clone()]))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Lot : un fichier qui n'est pas un PDF est refusé sans bloquer l'autre.
    let r = ent
        .importer_conventions_stage_for_actor(
            &adm,
            corps(vec![
                fichier.clone(),
                FichierImportBody {
                    nom_fichier: "photo.pdf".into(),
                    fichier_base64: b64(b"pas un pdf"),
                },
            ]),
        )
        .await
        .unwrap();
    assert!(r[0].id.is_some() && r[1].id.is_none() && r[1].refus.is_some());
    let id = r[0].id.unwrap();
    let doublon = ent
        .importer_conventions_stage_for_actor(&adm, corps(vec![fichier]))
        .await
        .unwrap();
    assert!(doublon[0].id.is_none());

    let confirmer = |signatures: &[&str]| ConfirmerImportBody {
        eleve_id: cast.eleve_lea_id,
        periode_id: Some(dec.periode),
        dispositif_code: None,
        entreprise_id: dec.organisme,
        du: d(2098, 12, 8),
        au: d(2098, 12, 12),
        signatures: signatures.iter().map(|s| s.to_string()).collect(),
    };
    assert!(matches!(
        ent.confirmer_import_stage_for_actor(&prof, id, confirmer(&["etablissement"]))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let partiel = ent
        .confirmer_import_stage_for_actor(&adm, id, confirmer(&["etablissement", "organisme"]))
        .await
        .unwrap();
    assert_eq!(partiel.etat, "a_verifier");
    assert_eq!(partiel.manquantes, ["responsables"]);
    assert!(partiel.stage_id.is_none());
    let (signes,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_stage WHERE etablissement_id = $1 AND periode_id = $2 AND etat = 'signe'",
    )
    .bind(etab)
    .bind(dec.periode)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(signes, 0);

    let fait = ent
        .confirmer_import_stage_for_actor(
            &adm,
            id,
            confirmer(&["etablissement", "organisme", "responsables"]),
        )
        .await
        .unwrap();
    assert_eq!(fait.etat, "confirmee");
    let stage = fait.stage_id.unwrap();
    let (etat, source): (String, String) = sqlx::query_as(
        "SELECT etat, source FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (etat.as_str(), source.as_str()),
        ("signe", "import_plateforme")
    );
    let p = ent.paquet_stage_for_actor(&adm, dec.periode).await.unwrap();
    assert!(p
        .lignes
        .iter()
        .any(|l| l.eleve_id == cast.eleve_lea_id && l.situation == "signe"));

    // Rapport et oral : l'élève dépose, l'établissement donne son avis ; la famille ne dépose pas.
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND (eleve_id = $2 OR user_id = $3)")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(cast.cpe.user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(cast.cpe.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let eleve = acteur(etab, cast.cpe.user_id, "eleve");
    let parent = acteur(etab, cast.parent_lea.user_id, "parent");
    let depot = DeposerRapportBody {
        nom_fichier: "rapport.pdf".into(),
        fichier_base64: b64(&pdf_unique()),
    };
    assert!(matches!(
        ent.deposer_rapport_stage_for_actor(&parent, stage, depot.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.deposer_rapport_stage_for_actor(&eleve, stage, depot.clone())
        .await
        .unwrap();
    assert!(matches!(
        ent.avis_rapport_stage_for_actor(
            &prof,
            stage,
            AvisRapportBody {
                avis: "satisfaisant".into(),
                appreciation: None
            },
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    ent.avis_rapport_stage_for_actor(
        &adm,
        stage,
        AvisRapportBody {
            avis: "satisfaisant".into(),
            appreciation: Some("Clair".into()),
        },
    )
    .await
    .unwrap();
    assert!(ent
        .deposer_rapport_stage_for_actor(&eleve, stage, depot)
        .await
        .is_err());
    ent.planifier_oral_stage_for_actor(
        &adm,
        stage,
        OralStageDto {
            le: d(2099, 1, 12),
            heure_min: 14 * 60,
            lieu: "Salle 12".into(),
            jury: "M. Flitwick".into(),
        },
    )
    .await
    .unwrap();
    let miens = ent.mes_rapports_stage_for_actor(&eleve).await.unwrap();
    let mien = miens.iter().find(|r| r.stage_id == stage).unwrap();
    assert!(!mien.peut_deposer && mien.oral.is_some());
    assert!(ent
        .pdf_rapport_stage_for_actor(&eleve, stage)
        .await
        .unwrap()
        .starts_with(b"%PDF-"));
}

#[tokio::test]
async fn st8_immersion_donnees_minimales_convention_et_presence() {
    let Some((ent, cast, _pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    let parent = acteur(etab, cast.parent_lea.user_id, "parent");
    let corps = CreerImmersionBody {
        nom: "Durand".into(),
        prenom: "Ana".into(),
        majeur: false,
        etablissement_origine: "Collège voisin".into(),
        contact_origine: None,
        accueil: "Atelier menuiserie".into(),
        referent_personne_id: None,
        du: d(2020, 3, 2),
        au: d(2020, 3, 4),
    };
    assert!(matches!(
        ent.creer_immersion_stage_for_actor(&parent, corps.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .creer_immersion_stage_for_actor(
            &adm,
            CreerImmersionBody {
                au: d(2020, 3, 31),
                ..corps.clone()
            }
        )
        .await
        .is_err());
    let i = ent
        .creer_immersion_stage_for_actor(&adm, corps)
        .await
        .unwrap();
    assert_eq!(i.etat, "attendue");
    let presence = PresenceImmersionBody {
        jour: d(2020, 3, 2),
        present: true,
    };
    assert!(ent
        .presence_immersion_stage_for_actor(&adm, i.id, presence.clone())
        .await
        .is_err());
    let i = ent
        .convention_immersion_stage_for_actor(
            &adm,
            i.id,
            ConventionImmersionBody {
                fichier_base64: Some(b64(&pdf_unique())),
                signe_origine: true,
                signe_accueil: true,
                signe_responsables: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(i.etat, "attendue");
    let i = ent
        .convention_immersion_stage_for_actor(
            &adm,
            i.id,
            ConventionImmersionBody {
                fichier_base64: None,
                signe_origine: true,
                signe_accueil: true,
                signe_responsables: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(i.etat, "convention_signee");
    assert!(matches!(
        ent.presence_immersion_stage_for_actor(&parent, i.id, presence.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.presence_immersion_stage_for_actor(&adm, i.id, presence)
        .await
        .unwrap();
    let l = ent.immersions_stage_for_actor(&adm).await.unwrap();
    assert!(l.iter().any(|x| x.id == i.id && x.presences.len() == 1));
    assert!(matches!(
        ent.immersions_stage_for_actor(&parent).await,
        Err(EntDbError::Forbidden)
    ));
}
