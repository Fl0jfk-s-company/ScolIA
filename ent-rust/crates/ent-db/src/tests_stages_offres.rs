//! Offres et candidatures, avenants, accueil au lycée et reprise de l'ancien module (socle 39, lots ST1 et ST7).

use super::*;
use crate::ref_commun::Acteur;
use crate::service::RefusMetier;
use crate::tests_stages_st1b::*;
use ent_types::stages_accueil::*;
use ent_types::stages_avenants::*;
use ent_types::stages_offres::*;
use ent_types::stages_pilotage::*;
use ent_types::stages_reprise::*;
use uuid::Uuid;

fn acteur<'a>(etab: Uuid, user: Uuid, role: &'a str) -> Acteur<'a> {
    Acteur {
        etablissement_id: etab,
        user_id: user,
        role,
    }
}

fn offre(intitule: &str) -> DeposerOffreBody {
    DeposerOffreBody {
        entreprise_id: None,
        organisme_propose: Some("Boulangerie Honeydukes".into()),
        commune: Some("Paris".into()),
        intitule: intitule.into(),
        description: None,
        conditions: None,
        dispositif_code: Some("observation_college".into()),
        places: 1,
        du: Some(d(2098, 12, 8)),
        au: Some(d(2098, 12, 12)),
    }
}

async fn compte(pool: &sqlx::PgPool, sql: &str, etab: Uuid) -> i64 {
    sqlx::query_as::<_, (i64,)>(sql)
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn st1_offre_validee_candidature_acceptee_puis_offre_pourvue() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    let lea = acteur(etab, cast.parent_lea.user_id, "parent");
    let tom = acteur(etab, cast.parent_tom.user_id, "parent");
    let dec = decor(&ent, &cast, &pool, true).await;

    let id = ent
        .deposer_offre_stage_for_actor(&tom, offre("Découvrir le métier"))
        .await
        .unwrap();
    // Sa propre offre reste visible de la famille qui l'a déposée.
    assert!(ent
        .offres_stage_for_actor(&tom)
        .await
        .unwrap()
        .iter()
        .any(|o| o.id == id && o.etat == "proposee"));
    // Pas encore publiée : invisible d'une autre famille, et personne ne candidate.
    assert!(!ent
        .offres_stage_for_actor(&lea)
        .await
        .unwrap()
        .iter()
        .any(|o| o.id == id));
    let publier = || DeciderOffreBody {
        decision: "publier".into(),
        entreprise_id: Some(dec.organisme),
        motif: None,
    };
    assert!(matches!(
        ent.decider_offre_stage_for_actor(&tom, id, publier()).await,
        Err(EntDbError::Forbidden)
    ));
    ent.decider_offre_stage_for_actor(&adm, id, publier())
        .await
        .unwrap();

    let candidature = || CandidaterBody {
        eleve_id: cast.eleve_lea_id,
        message: Some("J'aimerais beaucoup.".into()),
    };
    // Un parent ne candidate pas pour l'enfant d'un autre.
    assert!(ent
        .candidater_offre_stage_for_actor(&tom, id, candidature())
        .await
        .is_err());
    let c = ent
        .candidater_offre_stage_for_actor(&lea, id, candidature())
        .await
        .unwrap();
    assert!(ent
        .candidater_offre_stage_for_actor(&lea, id, candidature())
        .await
        .is_err());
    assert!(ent
        .candidatures_stage_for_actor(&tom, None)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != c));
    let accepter = || EtatCandidatureBody {
        etat: "acceptee".into(),
    };
    assert!(ent
        .changer_candidature_stage_for_actor(&lea, c, accepter())
        .await
        .is_err());
    ent.changer_candidature_stage_for_actor(&adm, c, accepter())
        .await
        .unwrap();
    let apres = ent.candidatures_stage_for_actor(&lea, None).await.unwrap();
    let ligne = apres.iter().find(|x| x.id == c).unwrap();
    assert_eq!(ligne.etat, "acceptee");
    let (etat,): (String,) =
        sqlx::query_as("SELECT etat FROM ent_stage WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(ligne.stage_id.expect("dossier"))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(etat, "trouve");
    let o = ent.offres_stage_for_actor(&adm).await.unwrap();
    assert_eq!(o.iter().find(|o| o.id == id).unwrap().etat, "pourvue");
}

#[tokio::test]
async fn st1_avenant_avant_le_depart_change_les_dates_et_refait_la_convention() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    let lea = acteur(etab, cast.parent_lea.user_id, "parent");
    let tom = acteur(etab, cast.parent_tom.user_id, "parent");
    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm.user_id, adm.role, corps_creation(&cast, &dec))
        .await
        .unwrap();
    ent.modifier_dossier_stage_for_actor(etab, adm.user_id, adm.role, s.id, corps_fiche(1, &dec))
        .await
        .unwrap();
    let demande = || DemanderAvenantBody {
        nouveau_du: Some(d(2098, 12, 9)),
        nouveau_au: Some(d(2098, 12, 12)),
        nouveau_tuteur_contact_id: None,
        motif: "Fermeture de l'entreprise le lundi".into(),
    };
    // Tant que rien n'est à signer, on modifie le dossier : pas d'avenant.
    assert!(ent
        .demander_avenant_stage_for_actor(&lea, s.id, demande())
        .await
        .is_err());
    sqlx::query("UPDATE ent_stage SET etat = 'a_signer' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(s.id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(ent
        .demander_avenant_stage_for_actor(&tom, s.id, demande())
        .await
        .is_err());
    let a = ent
        .demander_avenant_stage_for_actor(&lea, s.id, demande())
        .await
        .unwrap();
    assert!(ent
        .demander_avenant_stage_for_actor(&lea, s.id, demande())
        .await
        .is_err());
    let oui = || DeciderAvenantBody {
        accepter: true,
        reponse: None,
    };
    assert!(matches!(
        ent.decider_avenant_stage_for_actor(&lea, a, oui()).await,
        Err(EntDbError::Forbidden)
    ));
    ent.decider_avenant_stage_for_actor(&adm, a, oui())
        .await
        .unwrap();
    let (etat, du): (String, chrono::NaiveDate) =
        sqlx::query_as("SELECT etat, du FROM ent_stage WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(s.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((etat.as_str(), du), ("a_corriger", d(2098, 12, 9)));
    let l = ent
        .avenants_stage_for_actor(&lea, Some(s.id))
        .await
        .unwrap();
    assert_eq!(l.iter().find(|x| x.id == a).unwrap().etat, "applique");
}

/// Un avenant ne reste jamais bloqué, ne ressuscite pas un stage annulé, et ne rallonge pas un stage déjà parti.
#[tokio::test]
async fn st1_avenant_sans_objet_ou_abandonne() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    let lea = acteur(etab, cast.parent_lea.user_id, "parent");
    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm.user_id, adm.role, corps_creation(&cast, &dec))
        .await
        .unwrap();
    let mettre = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(sql)
                .bind(etab)
                .bind(s.id)
                .execute(&pool)
                .await
                .unwrap()
        }
    };
    let demande = |du, au| DemanderAvenantBody {
        nouveau_du: du,
        nouveau_au: au,
        nouveau_tuteur_contact_id: None,
        motif: "Changement de dates".into(),
    };
    let decision = |accepter: bool| DeciderAvenantBody {
        accepter,
        reponse: Some("vu ensemble".into()),
    };
    mettre("UPDATE ent_stage SET etat = 'signe', du = ent_aujourdhui_etab($1) + 3, au = ent_aujourdhui_etab($1) + 7 WHERE etablissement_id = $1 AND id = $2").await;
    let (jour,): (chrono::NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(&pool)
        .await
        .unwrap();
    let plus = |n: i64| Some(jour + chrono::Duration::days(n));
    let a = ent
        .demander_avenant_stage_for_actor(&lea, s.id, demande(plus(10), plus(14)))
        .await
        .unwrap();
    // Le stage annulé entre-temps ne revient pas par l'avenant.
    mettre("UPDATE ent_stage SET etat = 'annule' WHERE etablissement_id = $1 AND id = $2").await;
    assert!(ent
        .decider_avenant_stage_for_actor(&adm, a, decision(true))
        .await
        .is_err());
    // Le stage a commencé avant la réponse : décaler le début n'est plus possible.
    mettre("UPDATE ent_stage SET etat = 'en_cours', du = ent_aujourdhui_etab($1) - 1 WHERE etablissement_id = $1 AND id = $2").await;
    assert!(ent
        .decider_avenant_stage_for_actor(&adm, a, decision(true))
        .await
        .is_err());
    ent.decider_avenant_stage_for_actor(&adm, a, decision(false))
        .await
        .unwrap();
    // Accepté après le départ, jamais signé : il s'abandonne, et une nouvelle demande est possible.
    let b = ent
        .demander_avenant_stage_for_actor(&lea, s.id, demande(None, plus(9)))
        .await
        .unwrap();
    ent.decider_avenant_stage_for_actor(&adm, b, decision(true))
        .await
        .unwrap();
    assert!(ent
        .decider_avenant_stage_for_actor(&adm, b, decision(true))
        .await
        .is_err());
    ent.decider_avenant_stage_for_actor(&adm, b, decision(false))
        .await
        .unwrap();
    let l = ent
        .avenants_stage_for_actor(&lea, Some(s.id))
        .await
        .unwrap();
    assert_eq!(l.iter().find(|x| x.id == b).unwrap().etat, "annule");
    ent.demander_avenant_stage_for_actor(&lea, s.id, demande(None, plus(8)))
        .await
        .unwrap();
}

#[tokio::test]
async fn st7_accueil_au_lycee_et_impact_par_groupes() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    let lea = acteur(etab, cast.parent_lea.user_id, "parent");
    let dec = decor(&ent, &cast, &pool, true).await;
    let corps = || AccueillirBody {
        eleve_id: cast.eleve_lea_id,
        du: d(2098, 12, 8),
        au: d(2098, 12, 12),
        mode: "permanence".into(),
        classe_id: None,
        consigne: Some("Dossier métiers".into()),
    };
    assert!(matches!(
        ent.accueillir_stage_for_actor(&lea, corps()).await,
        Err(EntDbError::Forbidden)
    ));
    let id = ent.accueillir_stage_for_actor(&adm, corps()).await.unwrap();
    assert!(matches!(
        ent.accueillir_stage_for_actor(&adm, corps()).await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(ent
        .accueils_stage_for_actor(&adm)
        .await
        .unwrap()
        .iter()
        .any(|a| a.id == id));
    ent.retirer_accueil_stage_for_actor(&adm, id).await.unwrap();
    assert!(ent
        .accueils_stage_for_actor(&adm)
        .await
        .unwrap()
        .iter()
        .all(|a| a.id != id));
    // La requête de l'impact sur l'emploi du temps (classes, groupes, élèves nommés) s'exécute.
    let i = ent
        .impact_edt_stages_for_actor(
            &adm,
            &FiltreImpactEdtStages {
                periode_id: dec.periode,
                du: None,
                au: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(i.seances_effectif_reduit, 0);
}

#[tokio::test]
async fn st1_reprise_choix_a_la_main_et_rejouable() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = acteur(etab, cast.direction.user_id, "direction");
    let prof = acteur(etab, cast.prof.user_id, "prof");
    decor(&ent, &cast, &pool, true).await;
    let export: ExportAncienStages = serde_json::from_value(serde_json::json!({
        "conventions": [{
            "id": "conv-1", "status": "signed", "internshipKind": "stage_observation",
            "student": { "firstName": "Léa", "lastName": "Inconnue", "className": "3B" },
            "company": { "name": "Fleury et Bott", "postalCode": "75005", "city": "Paris" },
            "schedule": { "periodStart": "2097-03-02", "periodEnd": "2097-03-06" },
            "signatures": [{ "signToken": "secret" }]
        }],
        "offers": [{ "id": "off-1", "kind": "job_ete", "status": "approved", "companyName": "Ollivander",
                     "description": "Baguettes", "positionsCount": 2 }]
    }))
    .unwrap();
    assert!(matches!(
        ent.analyser_reprise_stages_for_actor(&prof, &export).await,
        Err(EntDbError::Forbidden)
    ));
    let a = ent
        .analyser_reprise_stages_for_actor(&dir, &export)
        .await
        .unwrap();
    assert_eq!((a.conventions.len(), a.offres), (1, 1));
    // Aucun élève ne porte ce nom : rien n'est proposé.
    assert!(a.conventions[0].candidats.is_empty());
    let corps = || AppliquerRepriseBody {
        export: export.clone(),
        choix: vec![ChoixEleveBody {
            source_id: "conv-1".into(),
            eleve_id: cast.eleve_tom_id,
        }],
        dispositif_declares: None,
    };
    let b = ent
        .appliquer_reprise_stages_for_actor(&dir, corps())
        .await
        .unwrap();
    assert_eq!((b.dossiers, b.offres, b.signees_a_enregistrer), (1, 1, 1));
    // Rejouer ne double rien.
    let b = ent
        .appliquer_reprise_stages_for_actor(&dir, corps())
        .await
        .unwrap();
    assert_eq!((b.dossiers, b.offres, b.organismes), (0, 0, 0));
    assert_eq!(
        compte(
            &pool,
            "SELECT count(*) FROM ent_stage WHERE etablissement_id = $1 AND source = 'reprise_nextjs'",
            etab
        )
        .await,
        1
    );
}

/// Les réglages affichés ont un effet : délibération imprimée, accord de tous les titulaires, stage chez un proche.
#[tokio::test]
async fn st1_reglages_delibration_accord_et_stage_chez_un_proche() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    crate::tests_demandes::fiche(&ent, etab, cast.direction.user_id, "direction", true).await;
    let (stage, version) =
        crate::tests_stages_convention::dossier_a_valider(&ent, &cast, &pool).await;
    sqlx::query(
        "UPDATE ent_stage_parametre SET accord_titulaires = 'tous', stage_famille = 'interdit',
                deliberation_ref = 'CA-2098-7', deliberation_le = DATE '2098-10-01' WHERE etablissement_id = $1",
    )
    .bind(etab)
    .execute(&pool)
    .await
    .unwrap();
    // Le tuteur a l'adresse d'un responsable de l'élève.
    let tuteur_est_proche = sqlx::query(
        "UPDATE ent_entreprise_contact c SET email = u.email
           FROM ent_stage s, ent_user u
          WHERE c.etablissement_id = $1 AND s.id = $2 AND c.id = s.tuteur_contact_id AND u.id = $3",
    )
    .bind(etab)
    .bind(stage)
    .bind(cast.parent_lea.user_id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(tuteur_est_proche.rows_affected(), 1);
    let s = ent
        .dossier_stage_for_actor(etab, adm.user_id, adm.role, stage)
        .await
        .unwrap();
    assert!(s
        .controles
        .iter()
        .any(|c| c.code == "stage_proche" && c.niveau == "bloquant"));
    sqlx::query("UPDATE ent_stage_parametre SET stage_famille = 'autorise_avec_alerte' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    let ctx = crate::documents_signature_signer::ContexteSignature {
        moteur: crate::tests_stages_convention::moteur(),
        horodatage: &crate::documents_signature::HorodatageAucun,
    };
    ent.valider_stage_for_actor(
        &adm,
        stage,
        ent_types::stages::ValiderStageBody {
            version,
            signataire_agent_id: None,
        },
        &ctx,
        "https://ent.example",
    )
    .await
    .expect("validation");
    let (regle,): (String,) = sqlx::query_as(
        "SELECT regle_titulaires FROM ent_doc_circuit WHERE etablissement_id = $1 AND nature_code = $2
          ORDER BY lance_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(crate::documents::CONVENTION_STAGE.code)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(regle, "tous");
    let pdf = ent
        .pdf_convention_stage_for_actor(&adm, stage)
        .await
        .unwrap();
    assert!(ent_pdf::releve::texte(&pdf).contains("CA-2098-7"));
}

#[tokio::test]
async fn st1_relance_sans_lieu_une_seule_fois() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let dec = decor(&ent, &cast, &pool, true).await;
    sqlx::query(
        "UPDATE ent_stage_periode SET du = ent_aujourdhui_etab($1) + 10, au = ent_aujourdhui_etab($1) + 14 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(dec.periode)
    .execute(&pool)
    .await
    .unwrap();
    // Le laboratoire n'affecte personne à la classe : la période vise Léa directement.
    sqlx::query(
        "UPDATE ent_stage_periode_public SET classe_id = NULL, eleve_id = $3 WHERE etablissement_id = $1 AND periode_id = $2",
    )
    .bind(etab)
    .bind(dec.periode)
    .bind(cast.eleve_lea_id)
    .execute(&pool)
    .await
    .unwrap();
    let relances = |pool: sqlx::PgPool| async move {
        compte(
            &pool,
            "SELECT count(*) FROM ent_stage_relance WHERE etablissement_id = $1",
            etab,
        )
        .await
    };
    let premiere = ent.relancer_periodes_stage_etab(etab).await;
    let une = relances(pool.clone()).await;
    assert!(une >= 1, "aucune relance : {premiere:?}");
    ent.relancer_periodes_stage_tache().await.unwrap();
    assert_eq!(relances(pool.clone()).await, une);
    // Décochées, elles ne partent plus.
    sqlx::query("DELETE FROM ent_stage_relance WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_stage_parametre (etablissement_id, relance_auto) VALUES ($1, false)
         ON CONFLICT (etablissement_id) DO UPDATE SET relance_auto = false",
    )
    .bind(etab)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(ent.relancer_periodes_stage_etab(etab).await.unwrap(), 0);
    assert_eq!(relances(pool.clone()).await, 0);
}

#[tokio::test]
async fn st7_eleve_accueilli_dans_une_classe_est_a_son_appel() {
    use chrono::Datelike;
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = acteur(etab, cast.administratif.user_id, "administratif");
    let mut jour = domain_eleve::horloge::jour_paris() + chrono::Duration::days(200);
    while jour.weekday().number_from_monday() > 5 {
        jour += chrono::Duration::days(1);
    }
    let code = format!("H{}", &Uuid::new_v4().simple().to_string()[..6]);
    let classe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle)
                 SELECT $1, $2, id, $3, $3 FROM ent_annee_scolaire WHERE etablissement_id = $2 AND courante")
        .bind(classe).bind(etab).bind(&code).execute(&pool).await.unwrap();
    // Un accueil resté d'un essai précédent sur ce jour ferait un conflit.
    sqlx::query("DELETE FROM ent_stage_accueil_interne WHERE etablissement_id = $1 AND eleve_id = $2 AND $3 BETWEEN du AND au")
        .bind(etab).bind(cast.eleve_lea_id).bind(jour).execute(&pool).await.unwrap();
    let accueil = ent
        .accueillir_stage_for_actor(
            &adm,
            AccueillirBody {
                eleve_id: cast.eleve_lea_id,
                du: jour,
                au: jour,
                mode: "classe".into(),
                classe_id: Some(classe),
                consigne: None,
            },
        )
        .await
        .unwrap();
    let t = |h| chrono::NaiveTime::from_hms_opt(h, 0, 0).unwrap();
    let c = ent
        .seed_creneau_du_jour(
            etab,
            &code,
            "ACC",
            cast.prof.user_id,
            jour,
            t(9),
            t(10),
            None,
        )
        .await
        .unwrap();
    let (_, lignes) = ent
        .ouvrir_appel(etab, c.id, jour, cast.prof.user_id, "prof")
        .await
        .unwrap();
    assert!(
        lignes.iter().any(|l| l.eleve_id == cast.eleve_lea_id),
        "l'élève accueilli est à l'appel"
    );
    ent.retirer_accueil_stage_for_actor(&adm, accueil)
        .await
        .unwrap();
}
