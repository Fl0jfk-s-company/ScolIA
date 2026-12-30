//! Socle 10 (emploi du temps), lot T6 : contraintes d'établissement et campagne de vœux.
//! Base locale de test (feature `labo`). Chaque test crée son propre établissement.

use super::*;
use crate::edt_contraintes_etab::CmdContrainteEtab;
use crate::edt_voeux::{CmdCampagne, CmdVoeu};
use crate::tests_edt_t1_t2::{acteur, adm, creer_salle, decor, dir, h, labo};
use crate::tests_edt_t5::service;
use chrono::{Datelike, NaiveDate};
use ent_auth::Role;
use sqlx::Row;
use uuid::Uuid;

fn prof(cast: &LaboCast, i: usize) -> Acteur<'static> {
    acteur(cast, cast.profs[i].user_id, Role::Prof)
}

fn plage(annee: Uuid, jour: i16) -> CmdContrainteEtab {
    CmdContrainteEtab {
        annee_id: annee,
        nature: "plage_interdite".into(),
        jour_semaine: Some(jour),
        heure_debut: Some(h(13, 0)),
        heure_fin: Some(h(18, 0)),
        libelle: "Mercredi après-midi sans cours".into(),
        ..Default::default()
    }
}

fn voeu(nature: &str, jour: i16) -> CmdVoeu {
    CmdVoeu {
        nature: nature.into(),
        jour_semaine: Some(jour),
        ..Default::default()
    }
}

fn indispo(jour: i16, motif: &str) -> CmdVoeu {
    CmdVoeu {
        motif_code: Some(motif.into()),
        ..voeu("indisponibilite", jour)
    }
}

async fn campagne_ouverte(ent: &PgEnt, cast: &LaboCast, annee: Uuid, plafond: i16) -> Uuid {
    let c = ent
        .edt_voeu_campagne_creer(
            &adm(cast),
            &CmdCampagne {
                annee_id: annee,
                libelle: "Vœux N+1".into(),
                plafond: Some(plafond),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    ent.edt_voeu_campagne_ouvrir(&dir(cast), c.id)
        .await
        .unwrap();
    c.id
}

fn est_forbidden<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn est_404<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn est_409<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::Conflit))
    )
}

#[tokio::test]
async fn t6_contraintes_creer_doublon_retirer_et_droits() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let d = decor(&ent, &cast).await;
    let a = adm(&cast);
    let c = ent
        .edt_contrainte_etab_creer(&a, &plage(d.annee_id, 3))
        .await
        .unwrap();
    assert_eq!(c.force, "dure");
    assert_eq!(c.origine, "saisie");
    assert!(
        est_409(
            ent.edt_contrainte_etab_creer(&a, &plage(d.annee_id, 3))
                .await
        ),
        "même contrainte active"
    );
    // Souple, niveau par défaut ; lieu indisponible ; déplacement entre deux sites.
    let mut souple = plage(d.annee_id, 6);
    souple.force = Some("souple".into());
    assert_eq!(
        ent.edt_contrainte_etab_creer(&a, &souple)
            .await
            .unwrap()
            .niveau
            .as_deref(),
        Some("normal")
    );
    let lieu = CmdContrainteEtab {
        annee_id: d.annee_id,
        nature: "lieu_indisponible".into(),
        lieu_id: Some(d.salle),
        libelle: "Salle en travaux".into(),
        ..Default::default()
    };
    ent.edt_contrainte_etab_creer(&a, &lieu).await.unwrap();
    // Une cible d'un autre établissement ou inexistante est refusée, jamais devinée.
    let mut hors = lieu.clone();
    hors.lieu_id = Some(Uuid::new_v4());
    hors.libelle = "Inconnue".into();
    assert!(ent.edt_contrainte_etab_creer(&a, &hors).await.is_err());
    // Droits : professeur et vie scolaire n'écrivent ni ne lisent.
    for refus in [prof(&cast, 0), acteur(&cast, cast.cpe.user_id, Role::Cpe)] {
        assert!(est_forbidden(
            ent.edt_contrainte_etab_creer(&refus, &plage(d.annee_id, 4))
                .await
        ));
        assert!(est_forbidden(
            ent.edt_contraintes_etab_lister(&refus, d.annee_id, false)
                .await
        ));
    }
    assert_eq!(
        ent.edt_contraintes_etab_lister(&a, d.annee_id, false)
            .await
            .unwrap()
            .len(),
        3
    );
    // Retrait : la ligne reste (historique), le doublon redevient possible.
    ent.edt_contrainte_etab_retirer(&a, c.id).await.unwrap();
    assert!(est_409(ent.edt_contrainte_etab_retirer(&a, c.id).await));
    assert_eq!(
        ent.edt_contraintes_etab_lister(&a, d.annee_id, false)
            .await
            .unwrap()
            .len(),
        2
    );
    let toutes = ent
        .edt_contraintes_etab_lister(&a, d.annee_id, true)
        .await
        .unwrap();
    assert_eq!(toutes.len(), 3);
    assert!(toutes
        .iter()
        .any(|x| x.id == c.id && x.retiree_le.is_some()));
    ent.edt_contrainte_etab_creer(&a, &plage(d.annee_id, 3))
        .await
        .unwrap();
    // Un autre établissement ne voit ni ne retire rien.
    let autre = Acteur {
        etablissement_id: Uuid::new_v4(),
        user_id: cast.direction.user_id,
        role: "direction",
    };
    assert!(ent.edt_contrainte_etab_retirer(&autre, c.id).await.is_err());
}

#[tokio::test]
async fn t6_contraintes_reconduction_et_reprise_083() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let d = decor(&ent, &cast).await;
    let a = adm(&cast);
    let e = cast.etablissement_id;
    let suivante = Uuid::new_v4();
    let debut = NaiveDate::from_ymd_opt(d.annee_debut.year() + 1, 9, 1).unwrap();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1,$2,$3,$4,$5)")
        .bind(suivante)
        .bind(e)
        .bind(format!("N+1 {suivante}"))
        .bind(debut)
        .bind(NaiveDate::from_ymd_opt(d.annee_debut.year() + 2, 6, 30).unwrap())
        .execute(ent.pool())
        .await
        .unwrap();
    let mut avec_dates = plage(d.annee_id, 3);
    avec_dates.valable_du = Some(d.annee_debut);
    avec_dates.valable_au = Some(d.annee_debut + chrono::Duration::days(30));
    ent.edt_contrainte_etab_creer(&a, &avec_dates)
        .await
        .unwrap();
    let mut classe = plage(d.annee_id, 2);
    classe.classe_id = Some(d.classe_4b);
    ent.edt_contrainte_etab_creer(&a, &classe).await.unwrap();
    let r = ent
        .edt_contraintes_etab_reconduire(&a, d.annee_id, suivante)
        .await
        .unwrap();
    assert_eq!(
        (r.reconduites, r.deja_presentes, r.ignorees_classe_ou_groupe),
        (1, 0, 1),
        "{r:?}"
    );
    let reconduites = ent
        .edt_contraintes_etab_lister(&a, suivante, false)
        .await
        .unwrap();
    assert_eq!(reconduites.len(), 1);
    assert_eq!(reconduites[0].origine, "reconduction");
    assert_eq!(
        reconduites[0].valable_du.unwrap().year(),
        d.annee_debut.year() + 1
    );
    // Rejouable : rien n'est dupliqué.
    let r2 = ent
        .edt_contraintes_etab_reconduire(&a, d.annee_id, suivante)
        .await
        .unwrap();
    assert_eq!((r2.reconduites, r2.deja_presentes), (0, 1));
    assert!(ent
        .edt_contraintes_etab_reconduire(&a, d.annee_id, d.annee_id)
        .await
        .is_err());

    // Reprise de 083 : seules les salles sont reprises.
    sqlx::query(
        "INSERT INTO ent_edt_contrainte (id, etablissement_id, kind, salle_code, jour_semaine, heure_debut, heure_fin, created_by_user_id)
         VALUES ($1,$2,'salle_indispo','B12',2,'08:00','10:00',$3), ($4,$2,'salle_indispo','NOPE',2,'08:00','10:00',$3),
                ($5,$2,'prof_indispo',NULL,1,NULL,NULL,$3)",
    )
    .bind(Uuid::new_v4())
    .bind(e)
    .bind(cast.administratif.user_id)
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .execute(ent.pool())
    .await
    .unwrap();
    let rep = ent
        .edt_contraintes_etab_reprendre_083(&a, d.annee_id)
        .await
        .unwrap();
    assert_eq!(
        (rep.reprises, rep.salle_inconnue, rep.personnes_non_reprises),
        (1, 1, 1),
        "{rep:?}"
    );
    let rep2 = ent
        .edt_contraintes_etab_reprendre_083(&a, d.annee_id)
        .await
        .unwrap();
    assert_eq!((rep2.reprises, rep2.deja_reprises), (0, 1));
}

#[tokio::test]
async fn t6_voeux_campagne_budget_statutaire_et_separation_des_collegues() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let d = decor(&ent, &cast).await;
    let (p0, p1) = (prof(&cast, 0), prof(&cast, 1));
    service(&ent, &cast, d.cours, p0.user_id).await;
    service(&ent, &cast, d.cours2, p1.user_id).await;
    // Pas de campagne : rien à saisir ; brouillon invisible d'un professeur.
    let c = ent
        .edt_voeu_campagne_creer(
            &adm(&cast),
            &CmdCampagne {
                annee_id: d.annee_id,
                libelle: "N+1".into(),
                plafond: Some(2),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(est_409(
        ent.edt_voeu_campagne_creer(
            &adm(&cast),
            &CmdCampagne {
                annee_id: d.annee_id,
                libelle: "bis".into(),
                ..Default::default()
            }
        )
        .await
    ));
    assert!(
        ent.edt_voeu_campagnes_lister(&p0).await.unwrap().is_empty(),
        "brouillon invisible"
    );
    assert!(est_404(
        ent.edt_voeu_poser(&p0, c.id, &voeu("pas_premiere_heure", 1))
            .await
    ));
    // Droits d'ouverture : direction ou secrétariat ; ni professeur ni vie scolaire.
    assert!(est_forbidden(ent.edt_voeu_campagne_ouvrir(&p0, c.id).await));
    ent.edt_voeu_campagne_ouvrir(&dir(&cast), c.id)
        .await
        .unwrap();
    assert!(est_409(
        ent.edt_voeu_campagne_ouvrir(&dir(&cast), c.id).await
    ));

    // Relance : deux concernés, aucun répondant.
    let rel = ent
        .edt_voeu_campagne_relancer(&adm(&cast), c.id)
        .await
        .unwrap();
    assert_eq!(
        (rel.concernes, rel.repondants, rel.retardataires.len()),
        (2, 0, 2)
    );
    // « Rien à demander » compte comme réponse et ne consomme rien.
    ent.edt_voeu_poser(
        &p1,
        c.id,
        &CmdVoeu {
            nature: "aucun".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let rel = ent
        .edt_voeu_campagne_relancer(&adm(&cast), c.id)
        .await
        .unwrap();
    assert_eq!(rel.retardataires, vec![p0.user_id]);

    // Budget de 2 : le statutaire et le RCD ne comptent pas.
    let v1 = ent
        .edt_voeu_poser(&p0, c.id, &voeu("pas_premiere_heure", 1))
        .await
        .unwrap();
    ent.edt_voeu_poser(&p0, c.id, &voeu("pas_derniere_heure", 2))
        .await
        .unwrap();
    assert!(
        est_409(
            ent.edt_voeu_poser(&p0, c.id, &voeu("pas_premiere_heure", 5))
                .await
        ),
        "budget épuisé"
    );
    let stat = ent
        .edt_voeu_poser(&p0, c.id, &indispo(3, "temps_partiel"))
        .await
        .unwrap();
    assert!(stat.statutaire);
    assert_eq!(stat.arbitrage, "accepte_dur");
    let rcd = CmdVoeu {
        creneau_code: Some("M2".into()),
        ..voeu("rcd_disponibilite", 4)
    };
    ent.edt_voeu_poser(&p0, c.id, &rcd).await.unwrap();
    // Un motif de santé n'existe pas ; une indisponibilité « autre » est un vœu fort à arbitrer (et consomme le budget).
    assert!(ent
        .edt_voeu_poser(&p0, c.id, &indispo(5, "maladie"))
        .await
        .is_err());
    assert!(est_409(
        ent.edt_voeu_poser(&p0, c.id, &indispo(5, "autre")).await
    ));

    // Un professeur ne lit jamais les vœux d'un collègue : ni la liste, ni la modification, ni le retrait, ni l'arbitrage.
    let mes_p1 = ent.edt_voeux_mes(&p1, c.id).await.unwrap();
    assert!(mes_p1.iter().all(|v| v.agent_user_id == p1.user_id));
    assert!(mes_p1.iter().all(|v| v.id != v1.id));
    assert!(est_forbidden(
        ent.edt_voeux_lister_campagne(&p1, c.id, Some(p0.user_id))
            .await
    ));
    assert!(est_forbidden(ent.edt_voeux_synthese(&p1, c.id).await));
    assert!(est_404(
        ent.edt_voeu_modifier(&p1, v1.id, &voeu("pas_premiere_heure", 2))
            .await
    ));
    assert!(est_404(ent.edt_voeu_retirer(&p1, v1.id).await));
    assert!(est_forbidden(
        ent.edt_voeu_arbitrer(&p1, v1.id, "accepte_dur", None).await
    ));
    // Un professeur non concerné (aucun service) ne peut rien poser.
    let hors = prof(&cast, 2);
    assert!(est_forbidden(
        ent.edt_voeu_poser(&hors, c.id, &voeu("pas_premiere_heure", 1))
            .await
    ));

    // Modifier et retirer ses vœux : le budget se libère.
    let modifie = ent
        .edt_voeu_modifier(&p0, v1.id, &voeu("pas_derniere_heure", 1))
        .await
        .unwrap();
    assert_eq!(modifie.nature, "pas_derniere_heure");
    ent.edt_voeu_retirer(&p0, v1.id).await.unwrap();
    ent.edt_voeu_poser(&p0, c.id, &voeu("pas_premiere_heure", 5))
        .await
        .unwrap();

    // Arbitrage : direction seule ; un refus demande une réponse ; trace dans le journal.
    let cible = ent
        .edt_voeux_mes(&p0, c.id)
        .await
        .unwrap()
        .into_iter()
        .find(|v| v.nature == "pas_derniere_heure" && v.jour_semaine == Some(2))
        .unwrap();
    assert!(est_forbidden(
        ent.edt_voeu_arbitrer(&adm(&cast), cible.id, "souple", None)
            .await
    ));
    assert!(
        ent.edt_voeu_arbitrer(&dir(&cast), cible.id, "refuse", None)
            .await
            .is_err(),
        "réponse obligatoire"
    );
    let arb = ent
        .edt_voeu_arbitrer(
            &dir(&cast),
            cible.id,
            "refuse",
            Some("Alignement de LV2 imposé"),
        )
        .await
        .unwrap();
    assert_eq!(arb.arbitrage, "refuse");
    assert_eq!(arb.reponse.as_deref(), Some("Alignement de LV2 imposé"));
    let vu = ent
        .edt_voeux_mes(&p0, c.id)
        .await
        .unwrap()
        .into_iter()
        .find(|v| v.id == cible.id)
        .unwrap();
    assert_eq!(
        vu.reponse.as_deref(),
        Some("Alignement de LV2 imposé"),
        "le professeur voit la réponse (EDT-145)"
    );

    // Synthèse : sans nom de motif d'autrui, comptes par professeur, plages demandées.
    let s = ent.edt_voeux_synthese(&dir(&cast), c.id).await.unwrap();
    assert_eq!((s.concernes, s.repondants), (2, 2));
    assert!(s
        .par_agent
        .iter()
        .any(|l| l.agent_user_id == p0.user_id && l.nb_statutaires == 1));
    assert!(!s.plages_demandees.is_empty());

    // Clôture : les vœux sont figés, aucun ajout, aucune modification, aucun arbitrage ; le journal est en ajout seul.
    let close = ent
        .edt_voeu_campagne_clore(&adm(&cast), c.id)
        .await
        .unwrap();
    assert_eq!(close.etat, "close");
    assert!(est_409(
        ent.edt_voeu_poser(&p0, c.id, &voeu("pas_premiere_heure", 1))
            .await
    ));
    assert!(est_409(ent.edt_voeu_retirer(&p0, cible.id).await));
    assert!(est_409(
        ent.edt_voeu_arbitrer(&dir(&cast), cible.id, "souple", None)
            .await
    ));
    assert!(
        sqlx::query("UPDATE ent_edt_voeu SET priorite = 1 WHERE id = $1")
            .bind(cible.id)
            .execute(ent.pool())
            .await
            .is_err(),
        "figé en base"
    );
    assert!(
        sqlx::query("DELETE FROM ent_edt_voeu_journal WHERE campagne_id = $1")
            .bind(c.id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_edt_voeu_journal WHERE campagne_id = $1 AND evenement = 'arbitrage'")
        .bind(c.id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(n, 1, "un seul arbitrage abouti");
    // Une nouvelle campagne est possible après la clôture.
    assert!(ent
        .edt_voeu_campagne_creer(
            &adm(&cast),
            &CmdCampagne {
                annee_id: d.annee_id,
                libelle: "bis".into(),
                ..Default::default()
            }
        )
        .await
        .is_ok());
}

#[tokio::test]
async fn t6_voeux_reconduction_n_vers_n_plus_1() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let d = decor(&ent, &cast).await;
    let e = cast.etablissement_id;
    let (p0, p1) = (prof(&cast, 0), prof(&cast, 1));
    service(&ent, &cast, d.cours, p0.user_id).await;
    service(&ent, &cast, d.cours2, p1.user_id).await;
    let n = campagne_ouverte(&ent, &cast, d.annee_id, 5).await;
    let v_prefere = ent
        .edt_voeu_poser(&p0, n, &voeu("demi_journee_libre", 3))
        .await;
    assert!(v_prefere.is_err(), "demi-journée requise");
    let libre = CmdVoeu {
        demi_journee: Some("apres_midi".into()),
        ..voeu("demi_journee_libre", 3)
    };
    let source = ent.edt_voeu_poser(&p0, n, &libre).await.unwrap();
    let statutaire = ent
        .edt_voeu_poser(&p0, n, &indispo(1, "decharge"))
        .await
        .unwrap();
    let autre = ent
        .edt_voeu_poser(&p1, n, &voeu("pas_premiere_heure", 2))
        .await
        .unwrap();
    ent.edt_voeu_campagne_clore(&dir(&cast), n).await.unwrap();

    // Année suivante, avec un service pour chacun et sa campagne ouverte.
    let suivante = Uuid::new_v4();
    let y = d.annee_debut.year() + 1;
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1,$2,$3,$4,$5)")
        .bind(suivante)
        .bind(e)
        .bind(format!("N+1 {suivante}"))
        .bind(NaiveDate::from_ymd_opt(y, 9, 1).unwrap())
        .bind(NaiveDate::from_ymd_opt(y + 1, 6, 30).unwrap())
        .execute(ent.pool())
        .await
        .unwrap();
    let classe_suivante = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,'4B','4B')")
        .bind(classe_suivante)
        .bind(e)
        .bind(suivante)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, classe_id)
         VALUES ($1, $2, $3, $4, 'Maths', $5)",
    )
    .bind(Uuid::new_v4())
    .bind(e)
    .bind(suivante)
    .bind(p0.user_id)
    .bind(classe_suivante)
    .execute(ent.pool())
    .await
    .unwrap();
    let n1 = campagne_ouverte(&ent, &cast, suivante, 5).await;

    // Rien n'est repris d'office : le professeur voit SES propositions seulement.
    assert!(ent.edt_voeux_mes(&p0, n1).await.unwrap().is_empty());
    let props = ent
        .edt_voeux_reconduction_propositions(&p0, n1)
        .await
        .unwrap();
    let ids: Vec<Uuid> = props.iter().map(|v| v.id).collect();
    assert!(ids.contains(&source.id) && ids.contains(&statutaire.id) && !ids.contains(&autre.id));
    // Reconduire le vœu d'un collègue est refusé comme s'il n'existait pas.
    assert!(est_404(ent.edt_voeu_reconduire(&p0, n1, autre.id).await));
    let r = ent.edt_voeu_reconduire(&p0, n1, source.id).await.unwrap();
    assert_eq!(r.reconduit_de_voeu_id, Some(source.id));
    assert_eq!(r.arbitrage, "en_attente");
    assert!(
        est_409(ent.edt_voeu_reconduire(&p0, n1, source.id).await),
        "une seule fois"
    );
    // Un statutaire reconduit repart en attente : la décision de l'an passé ne vaut pas pour cette année.
    let rs = ent
        .edt_voeu_reconduire(&p0, n1, statutaire.id)
        .await
        .unwrap();
    assert!(rs.statutaire);
    assert_eq!(rs.arbitrage, "en_attente");
    let restantes = ent
        .edt_voeux_reconduction_propositions(&p0, n1)
        .await
        .unwrap();
    assert!(restantes.is_empty());
    // Un vœu d'une campagne de la même année n'est pas reconductible.
    assert!(est_404(ent.edt_voeu_reconduire(&p0, n1, r.id).await));
    // Le professeur sans service dans l'année suivante n'est pas concerné.
    assert!(est_forbidden(
        ent.edt_voeu_reconduire(&p1, n1, autre.id).await
    ));
}

#[tokio::test]
async fn t6_schema_sans_champ_de_sante_et_cinq_motifs() {
    let Some((ent, _cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let colonnes: Vec<String> = sqlx::query(
        "SELECT column_name FROM information_schema.columns
          WHERE table_name IN ('ent_edt_voeu', 'ent_edt_voeu_campagne', 'ent_edt_voeu_journal', 'ent_edt_contrainte_etab')",
    )
    .fetch_all(ent.pool())
    .await
    .unwrap()
    .iter()
    .map(|r| r.get::<String, _>(0))
    .collect();
    assert!(colonnes.len() > 40);
    for c in &colonnes {
        for interdit in [
            "sante",
            "maladie",
            "medic",
            "handicap",
            "enfant",
            "famille",
            "syndic",
            "arret",
            "pathologie",
        ] {
            assert!(!c.contains(interdit), "colonne suspecte : {c}");
        }
    }
    // Exactement cinq motifs codés (R-E29), et jamais un motif libre.
    let def: String = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = 'ent_edt_voeu'::regclass AND pg_get_constraintdef(oid) LIKE '%service_partage%'",
    )
    .fetch_one(ent.pool())
    .await
    .unwrap();
    for m in [
        "service_partage",
        "temps_partiel",
        "decharge",
        "formation",
        "autre",
    ] {
        assert!(def.contains(m), "{m} manque : {def}");
    }
    assert_eq!(def.matches('\'').count() / 2, 5, "{def}");
    // Aucune colonne JSON (D-036).
    let json: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns WHERE data_type IN ('json', 'jsonb', 'ARRAY')
            AND table_name IN ('ent_edt_voeu', 'ent_edt_voeu_campagne', 'ent_edt_voeu_journal', 'ent_edt_contrainte_etab')",
    )
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(json, 0);
    let _ = creer_salle; // import partagé avec les autres lots
}

// ───────────────────────── T7 : diagnostic de faisabilité ─────────────────────────

#[tokio::test]
async fn t7_diagnostic_nomme_les_impossibilites_sans_rien_ecrire() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let d = decor(&ent, &cast).await;
    let e = cast.etablissement_id;
    let p0 = prof(&cast, 0);
    service(&ent, &cast, d.cours, p0.user_id).await;
    let version = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_edt_version (id, etablissement_id, annee_id, libelle) VALUES ($1,$2,$3,'Brouillon T7')")
        .bind(version)
        .bind(e)
        .bind(d.annee_id)
        .execute(ent.pool())
        .await
        .unwrap();
    let besoin = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_edt_besoin (id, etablissement_id, version_id, annee_id, cours_id, heures_hebdo) VALUES ($1,$2,$3,$4,$5,40)")
        .bind(besoin)
        .bind(e)
        .bind(version)
        .bind(d.annee_id)
        .bind(d.cours)
        .execute(ent.pool())
        .await
        .unwrap();
    // 60 pièces d'un créneau (plus que la grille de la semaine), un bloc de 12 créneaux et une pièce de labo sans salle de labo.
    for i in 0..60 {
        sqlx::query("INSERT INTO ent_edt_piece (id, etablissement_id, besoin_id, duree_creneaux, ordre) VALUES ($1,$2,$3,1,$4)")
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(besoin)
            .bind(i + 1)
            .execute(ent.pool())
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO ent_edt_piece (id, etablissement_id, besoin_id, duree_creneaux, ordre) VALUES ($1,$2,$3,12,100)")
        .bind(Uuid::new_v4())
        .bind(e)
        .bind(besoin)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_edt_piece (id, etablissement_id, besoin_id, duree_creneaux, type_lieu, ordre) VALUES ($1,$2,$3,1,'labo_t7',101)")
        .bind(Uuid::new_v4())
        .bind(e)
        .bind(besoin)
        .execute(ent.pool())
        .await
        .unwrap();
    let avant: i64 = sqlx::query_scalar("SELECT (SELECT count(*) FROM ent_edt_piece WHERE etablissement_id = $1) + (SELECT count(*) FROM ent_edt_placement WHERE etablissement_id = $1)")
        .bind(e)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    let r = ent.edt_diagnostic(&dir(&cast), version).await.unwrap();
    assert!(!r.faisable);
    let codes: Vec<&str> = r.bloquants.iter().map(|p| p.code.as_str()).collect();
    for attendu in [
        "intervenant_surcharge",
        "public_surcharge",
        "piece_impossible",
        "lieu_specialise_insuffisant",
    ] {
        assert!(codes.contains(&attendu), "{attendu} manque : {codes:?}");
    }
    let s = r
        .bloquants
        .iter()
        .find(|p| p.code == "intervenant_surcharge")
        .unwrap();
    assert!(s
        .objets
        .iter()
        .any(|o| o.genre == "intervenant" && o.id == Some(p0.user_id)));
    assert!(s
        .objets
        .iter()
        .any(|o| o.genre == "cours" && o.id == Some(d.cours)));
    assert!(r
        .avertissements
        .iter()
        .any(|p| p.code == "service_charge_elevee"));
    // Une indisponibilité dure arbitrée réduit la capacité sans exposer son motif.
    let n = campagne_ouverte(&ent, &cast, d.annee_id, 5).await;
    let v = ent
        .edt_voeu_poser(&p0, n, &indispo(1, "decharge"))
        .await
        .unwrap();
    let r2 = ent.edt_diagnostic(&adm(&cast), version).await.unwrap();
    let c2 = r2
        .bloquants
        .iter()
        .find(|p| p.code == "intervenant_surcharge")
        .unwrap()
        .capacite;
    let c1 = s.capacite;
    assert!(
        c2 < c1,
        "{c2:?} < {c1:?} : le lundi indisponible retire des créneaux"
    );
    assert!(!serde_json::to_string(&r2).unwrap().contains("decharge"));
    let _ = v;
    // Aucune écriture, droits et séparation.
    let apres: i64 = sqlx::query_scalar("SELECT (SELECT count(*) FROM ent_edt_piece WHERE etablissement_id = $1) + (SELECT count(*) FROM ent_edt_placement WHERE etablissement_id = $1)")
        .bind(e)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(avant, apres);
    assert!(est_forbidden(ent.edt_diagnostic(&p0, version).await));
    assert!(est_404(
        ent.edt_diagnostic(&dir(&cast), Uuid::new_v4()).await
    ));
    let autre = Acteur {
        etablissement_id: Uuid::new_v4(),
        user_id: cast.direction.user_id,
        role: "direction",
    };
    assert!(ent.edt_diagnostic(&autre, version).await.is_err());
}

/// Un vœu sur un créneau, une contrainte de deux semaines et le samedi ouvré : la capacité suit exactement.
#[tokio::test]
async fn t7_diagnostic_creneau_nomme_contrainte_datee_et_samedi() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let d = decor(&ent, &cast).await;
    let e = cast.etablissement_id;
    let p0 = prof(&cast, 0);
    service(&ent, &cast, d.cours, p0.user_id).await;
    let (version, besoin) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_edt_version (id, etablissement_id, annee_id, libelle) VALUES ($1,$2,$3,'Brouillon T7 bis')")
        .bind(version)
        .bind(e)
        .bind(d.annee_id)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_edt_besoin (id, etablissement_id, version_id, annee_id, cours_id, heures_hebdo) VALUES ($1,$2,$3,$4,$5,40)")
        .bind(besoin)
        .bind(e)
        .bind(version)
        .bind(d.annee_id)
        .bind(d.cours)
        .execute(ent.pool())
        .await
        .unwrap();
    // Assez de pièces pour dépasser toute grille : la capacité est toujours rendue.
    for i in 0..100 {
        sqlx::query("INSERT INTO ent_edt_piece (id, etablissement_id, besoin_id, duree_creneaux, ordre) VALUES ($1,$2,$3,1,$4)")
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(besoin)
            .bind(i + 1)
            .execute(ent.pool())
            .await
            .unwrap();
    }
    let capacite = || {
        let (ent, cast) = (&ent, &cast);
        async move {
            let r = ent.edt_diagnostic(&dir(cast), version).await.unwrap();
            r.bloquants
                .iter()
                .find(|p| p.code == "intervenant_surcharge")
                .and_then(|p| p.capacite)
                .expect("capacité")
        }
    };
    let grille: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT code, demi_journee, heure_debut < '18:00' AND heure_fin > '13:00' FROM ent_grille_horaire
          WHERE etablissement_id = $1 AND site_id IS NULL ORDER BY heure_debut, ordre",
    )
    .bind(e)
    .fetch_all(ent.pool())
    .await
    .unwrap();
    let base = capacite().await;
    assert_eq!(base, 5 * grille.len() as i64, "témoin : cinq jours entiers");
    // Indisponible le lundi au premier créneau : un créneau de moins, pas la journée.
    let n = campagne_ouverte(&ent, &cast, d.annee_id, 5).await;
    let un_creneau = CmdVoeu {
        creneau_code: Some(grille[0].0.clone()),
        ..indispo(1, "decharge")
    };
    ent.edt_voeu_poser(&p0, n, &un_creneau).await.unwrap();
    assert_eq!(capacite().await, base - 1);
    // Deux semaines sans mercredi après-midi : la semaine type ne change pas.
    let mut courte = plage(d.annee_id, 3);
    courte.valable_du = Some(d.annee_debut + chrono::Duration::days(30));
    courte.valable_au = Some(d.annee_debut + chrono::Duration::days(43));
    ent.edt_contrainte_etab_creer(&adm(&cast), &courte)
        .await
        .unwrap();
    assert_eq!(capacite().await, base - 1);
    // Témoin : la même plage toute l'année, un autre jour, compte.
    ent.edt_contrainte_etab_creer(&adm(&cast), &plage(d.annee_id, 4))
        .await
        .unwrap();
    let touches = grille.iter().filter(|g| g.2).count() as i64;
    assert!(touches > 0);
    assert_eq!(capacite().await, base - 1 - touches);
    // Samedi matin ouvré au profil : ses créneaux du matin s'ajoutent.
    sqlx::query("INSERT INTO ent_etablissement_profil (etablissement_id, nom_officiel) VALUES ($1, 'Lycée de test') ON CONFLICT DO NOTHING")
        .bind(e)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_etablissement_jour_ouvre (id, etablissement_id, jour, matin, apres_midi) VALUES ($1,$2,'sam',true,false)
         ON CONFLICT (etablissement_id, jour) DO UPDATE SET matin = true, apres_midi = false",
    )
    .bind(Uuid::new_v4())
    .bind(e)
    .execute(ent.pool())
    .await
    .unwrap();
    let matin = grille.iter().filter(|g| g.1 == "matin").count() as i64;
    assert_eq!(capacite().await, base - 1 - touches + matin);
}
