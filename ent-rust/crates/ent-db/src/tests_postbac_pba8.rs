//! Socle 51, lot PBA8 : échanges CFA ↔ UFA (export figé, import en proposition, écarts, resynchronisation).

use super::*;
use crate::postbac_pba6::rythme_en_semaines;
use crate::postbac_pba7::NouveauContrat;
use crate::postbac_pba8::LigneImport;
use crate::tests_evaluations_v1::{d, evaluation, monde_v1, note, PROF};
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};
use domain_eleve::evaluation_moteur::Comptage;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn siret_valide() -> String {
    loop {
        let n = Uuid::new_v4().as_u128() % 10_000_000_000_000;
        for d in 0..10 {
            let s = format!("{n:013}{d}");
            if domain_eleve::siret_cle_valide(&s) {
                return s;
            }
        }
    }
}

#[tokio::test]
async fn export_fige_import_en_proposition_ecarts() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let coo = cast.direction.user_id;
    donner(
        &ent,
        etab,
        coo,
        &[
            "interop.cfa",
            "apprentissage.contrats",
            "apprentissage.calendrier",
        ],
    )
    .await;
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let groupe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,'Apprentis PBA8')")
        .bind(groupe).bind(etab).bind(annee).bind(format!("P8{}", &groupe.simple().to_string()[..8])).execute(ent.pool_verif()).await.unwrap();
    let eleve = cast.eleve_lea_id;
    let (debut_annee,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let mut lundi = debut_annee + Duration::days(8);
    while lundi.format("%u").to_string() != "1" {
        lundi += Duration::days(1);
    }
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut) VALUES (gen_random_uuid(),$1,$2,$3,$4,$5)")
        .bind(etab).bind(annee).bind(eleve).bind(groupe).bind(lundi - Duration::days(7)).execute(ent.pool_verif()).await.unwrap();
    let jours: Vec<(NaiveDate, String)> =
        rythme_en_semaines(lundi, lundi + Duration::days(363), 1, 1, true)
            .unwrap()
            .into_iter()
            .map(|(d, l)| (d, l.to_string()))
            .collect();
    let cal = ent
        .alternance_creer(etab, coo, "direction", groupe, annee, "1/1", &jours)
        .await
        .unwrap();
    ent.alternance_publier(etab, coo, "direction", cal)
        .await
        .unwrap();

    // Contrat copie du CFA.
    let siret = siret_valide();
    let employeur = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, siret, created_by_user_id) VALUES ($1,$2,'Atelier CFA',$3,$4)")
        .bind(employeur).bind(etab).bind(&siret).bind(coo).execute(ent.pool_verif()).await.unwrap();
    let ref_cfa = format!("CFA-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let c = ent
        .contrat_enregistrer(
            etab,
            coo,
            "direction",
            &NouveauContrat {
                eleve_id: eleve,
                source: "cfa_externe".into(),
                reference_source: Some(ref_cfa.clone()),
                employeur_entreprise_id: employeur,
                siret_execution: siret.clone(),
                diplome_code: "BTS-MCO".into(),
                rncp_code: None,
                opco_code: None,
                debut: lundi,
                fin: lundi + Duration::days(364),
                debut_formation: Some(lundi),
                numero_depot: None,
                etat_initial: "projet".into(),
                duree_derogatoire: false,
            },
        )
        .await
        .unwrap();

    // Le contrat est en cours (déposé) : seuls les contrats signés et au-delà sont exportés.
    sqlx::query(
        "UPDATE ent_apprentissage_contrat SET etat = 'en_cours', numero_depot = $2 WHERE id = $1",
    )
    .bind(c)
    .bind(format!("D{}", &Uuid::new_v4().simple().to_string()[..8]))
    .execute(ent.pool_verif())
    .await
    .unwrap();

    // ── Déclaration : droit, champs ──
    assert!(matches!(
        ent.echange_cfa_declarer(
            etab,
            cast.parent_lea.user_id,
            "parent",
            "CFA Sud",
            "csv",
            "mensuelle",
            &["jours_absents".into()]
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .echange_cfa_declarer(
            etab,
            coo,
            "direction",
            "CFA Sud",
            "csv",
            "mensuelle",
            &["secret".into()]
        )
        .await
        .is_err());
    assert!(ent
        .echange_cfa_declarer(
            etab,
            coo,
            "direction",
            "CFA Sud",
            "csv",
            "jamais",
            &["jours_absents".into()]
        )
        .await
        .is_err());
    let ech = ent
        .echange_cfa_declarer(
            etab,
            coo,
            "direction",
            "CFA Sud",
            "csv",
            "mensuelle",
            &[
                "jours_centre_attendus".into(),
                "jours_absents".into(),
                "dates_contrat".into(),
            ],
        )
        .await
        .unwrap();
    assert!(!ent
        .echanges_cfa(etab, coo, "direction")
        .await
        .unwrap()
        .is_empty());

    // ── Export figé : un mois qui contient des jours en centre ──
    let mois = lundi;
    let ex = ent
        .export_assiduite_arreter(etab, coo, "direction", ech, mois)
        .await
        .unwrap();
    let l = ex
        .lignes
        .iter()
        .find(|l| l.contrat_id == c)
        .expect("ligne du contrat");
    assert!(l.jours_centre_attendus > 0 && l.jours_absents == 0, "{l:?}");
    assert_eq!(ex.empreinte.len(), 64);
    assert_eq!(
        ent.export_assiduite_lire(etab, coo, "direction", ex.id)
            .await
            .unwrap()
            .empreinte,
        ex.empreinte
    );
    assert!(
        sqlx::query("UPDATE ent_apprentissage_export SET nb_lignes = 0 WHERE id = $1")
            .bind(ex.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "export figé"
    );
    assert!(
        sqlx::query("DELETE FROM ent_apprentissage_export_ligne WHERE export_id = $1")
            .bind(ex.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        ent.export_assiduite_arreter(etab, coo, "direction", Uuid::new_v4(), mois)
            .await
            .is_err(),
        "échange inconnu"
    );

    // ── Import d'assiduité : écart signalé, jamais écrasé ──
    let imp = ent
        .import_cfa_recevoir(
            etab,
            coo,
            "direction",
            ech,
            "assiduite",
            &[LigneImport {
                reference: ref_cfa.clone(),
                mois: Some(mois),
                jours_absents_cfa: Some(3),
                ..Default::default()
            }],
        )
        .await
        .unwrap();
    let ecarts = ent
        .import_cfa_ecarts(etab, coo, "direction", imp)
        .await
        .unwrap();
    assert_eq!(ecarts.len(), 1);
    assert_eq!(
        (
            ecarts[0].nature,
            ecarts[0].valeur_cfa.as_str(),
            ecarts[0].valeur_scolia.as_str()
        ),
        ("absences", "3", "0")
    );
    let ex2 = ent
        .export_assiduite_arreter(etab, coo, "direction", ech, mois)
        .await
        .unwrap();
    assert_eq!(
        ex2.lignes
            .iter()
            .find(|l| l.contrat_id == c)
            .unwrap()
            .jours_absents,
        0,
        "l'import n'écrase pas l'assiduité de ScolIA"
    );
    assert!(
        ent.import_cfa_recevoir(
            etab,
            coo,
            "direction",
            ech,
            "assiduite",
            &[LigneImport {
                reference: "x".into(),
                ..Default::default()
            }]
        )
        .await
        .is_err(),
        "ligne incomplète"
    );

    // ── Import de contrats : proposition, jamais de création seule ──
    let nouvelle_ref = format!("CFA-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let imp2 = ent
        .import_cfa_recevoir(
            etab,
            coo,
            "direction",
            ech,
            "contrats",
            &[
                LigneImport {
                    reference: ref_cfa.clone(),
                    siret: Some(siret.clone()),
                    diplome_code: Some("BTS-CG".into()),
                    debut: Some(lundi),
                    fin: Some(lundi + Duration::days(364)),
                    ..Default::default()
                },
                LigneImport {
                    reference: nouvelle_ref.clone(),
                    siret: Some(siret.clone()),
                    diplome_code: Some("BTS-CG".into()),
                    debut: Some(lundi + Duration::days(800)),
                    fin: Some(lundi + Duration::days(1164)),
                    ..Default::default()
                },
            ],
        )
        .await
        .unwrap();
    let (avant,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_apprentissage_contrat WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let ecarts = ent
        .import_cfa_ecarts(etab, coo, "direction", imp2)
        .await
        .unwrap();
    assert!(ecarts
        .iter()
        .any(|e| e.nature == "diplome" && e.contrat_id == Some(c)));
    assert!(ecarts
        .iter()
        .any(|e| e.nature == "contrat_inconnu" && e.reference == nouvelle_ref));
    let (apres,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_apprentissage_contrat WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avant, apres, "aucun contrat créé sans validation");
    let lignes = ent
        .import_cfa_lignes(etab, coo, "direction", imp2)
        .await
        .unwrap();
    assert!(lignes.iter().all(|l| l.statut == "proposee"));
    let nouvelle = lignes
        .iter()
        .find(|l| l.reference == nouvelle_ref)
        .unwrap()
        .id;
    let autre_eleve = cast.eleve_tom_id;
    let c2 = ent
        .import_cfa_valider_contrat(etab, coo, "direction", nouvelle, autre_eleve, employeur)
        .await
        .unwrap();
    assert!(
        ent.import_cfa_valider_contrat(etab, coo, "direction", nouvelle, autre_eleve, employeur)
            .await
            .is_err(),
        "déjà traitée"
    );
    assert_eq!(
        ent.contrat_lire(etab, coo, "direction", c2)
            .await
            .unwrap()
            .0
            .reference_source
            .as_deref(),
        Some(nouvelle_ref.as_str())
    );
    let rejetee = lignes.iter().find(|l| l.reference == ref_cfa).unwrap().id;
    ent.import_cfa_rejeter(etab, coo, "direction", rejetee)
        .await
        .unwrap();
    assert!(
        sqlx::query("UPDATE ent_apprentissage_import_ligne SET diplome_code = 'X' WHERE id = $1")
            .bind(rejetee)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "contenu reçu immuable"
    );

    // ── Resynchronisation : constat daté, contrat inchangé ──
    let n = ent
        .contrat_resynchroniser(etab, coo, "direction", c, imp2, lundi)
        .await
        .unwrap();
    assert_eq!(n, 1);
    let (contrat, faits) = ent.contrat_lire(etab, coo, "direction", c).await.unwrap();
    assert_eq!(
        contrat.diplome_code, "BTS-MCO",
        "la copie n'est pas écrasée"
    );
    assert!(faits.iter().any(|f| f.nature == "resynchronisation"));
}

#[tokio::test]
async fn export_evaluations_moyenne_par_matiere_figee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let (etab, coo) = (w.etab, w.direction);
    donner(&ent, etab, coo, &["interop.cfa", "apprentissage.contrats"]).await;
    let eleve = w.eleves_a[0];
    let siret = siret_valide();
    let employeur = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, siret, created_by_user_id) VALUES ($1,$2,'Atelier évaluations',$3,$4)")
        .bind(employeur).bind(etab).bind(&siret).bind(coo).execute(ent.pool_verif()).await.unwrap();
    let c = ent
        .contrat_enregistrer(
            etab,
            coo,
            "direction",
            &NouveauContrat {
                eleve_id: eleve,
                source: "cfa_externe".into(),
                reference_source: Some(format!("EV-{}", &Uuid::new_v4().simple().to_string()[..8])),
                employeur_entreprise_id: employeur,
                siret_execution: siret,
                diplome_code: "BTS-MCO".into(),
                rncp_code: None,
                opco_code: None,
                debut: d(2031, 9, 1),
                fin: d(2033, 8, 31),
                debut_formation: Some(d(2031, 9, 1)),
                numero_depot: None,
                etat_initial: "projet".into(),
                duree_derogatoire: false,
            },
        )
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_apprentissage_contrat SET etat = 'en_cours', numero_depot = $2 WHERE id = $1",
    )
    .bind(c)
    .bind(format!("D{}", &Uuid::new_v4().simple().to_string()[..8]))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // 10/20 et 9/10, toutes deux publiées : (10 + 18) / 2 = 14. Une troisième, non publiée, n'est jamais exportée.
    let e1 = evaluation(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 10, 10),
        "DS1",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    let e2 = evaluation(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 11, 10),
        "DS2",
        10.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    let e3 = evaluation(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 12, 10),
        "DS3",
        20.0,
        1.0,
        Comptage::Normal,
        false,
    )
    .await;
    for (ev, v) in [(e1, 10_000), (e2, 9_000), (e3, 2_000)] {
        ent.eva_v1_ecrire_resultat_for_actor(etab, w.prof, PROF, &note(ev, eleve, v))
            .await
            .unwrap();
    }

    assert!(matches!(
        ent.echange_cfa_declarer(
            etab,
            cast.parent_lea.user_id,
            "parent",
            "CFA Sud",
            "csv",
            "semestrielle",
            &["moyennes_matieres".into()]
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let sans = ent
        .echange_cfa_declarer(
            etab,
            coo,
            "direction",
            "CFA Sud",
            "csv",
            "mensuelle",
            &["jours_absents".into()],
        )
        .await
        .unwrap();
    assert!(
        ent.export_evaluations_arreter(etab, coo, "direction", sans, d(2031, 9, 1), d(2032, 1, 31))
            .await
            .is_err(),
        "l'échange ne déclare pas les moyennes"
    );
    let ech = ent
        .echange_cfa_declarer(
            etab,
            coo,
            "direction",
            "CFA Sud",
            "csv",
            "semestrielle",
            &["moyennes_matieres".into()],
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.export_evaluations_arreter(
            etab,
            cast.parent_lea.user_id,
            "parent",
            ech,
            d(2031, 9, 1),
            d(2032, 1, 31)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.export_evaluations_arreter(etab, coo, "direction", ech, d(2032, 1, 31), d(2031, 9, 1))
            .await
            .is_err(),
        "période inversée"
    );

    let ev = ent
        .export_evaluations_arreter(etab, coo, "direction", ech, d(2031, 9, 1), d(2032, 1, 31))
        .await
        .unwrap();
    let l = ev
        .lignes
        .iter()
        .find(|l| l.contrat_id == c)
        .expect("ligne d'évaluation du contrat");
    assert_eq!(
        (l.moyenne_sur_20.as_str(), l.nb_notes),
        ("14.00", 2),
        "{l:?}"
    );
    assert_eq!(
        ent.export_evaluations_lire(etab, coo, "direction", ev.id)
            .await
            .unwrap()
            .empreinte,
        ev.empreinte
    );
    assert!(
        sqlx::query(
            "UPDATE ent_apprentissage_export_evaluation SET nb_notes = 5 WHERE export_id = $1"
        )
        .bind(ev.id)
        .execute(ent.pool_verif())
        .await
        .is_err(),
        "export figé"
    );
    assert!(
        sqlx::query("DELETE FROM ent_apprentissage_export_evaluation WHERE export_id = $1")
            .bind(ev.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'interop.envoi'").bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(n >= 1, "événement interop.envoi publié");
}
