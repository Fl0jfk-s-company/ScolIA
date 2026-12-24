//! Socle 13, lot D1 : brique discipline et incidents, éprouvés contre PostgreSQL (labo).
//!
//! « Qui voit quoi » d'abord : un incident à trois élèves (auteur présumé, victime, témoin) ; la famille de l'auteur
//! lit le texte rédigé pour elle et jamais le texte interne ; la famille privée de vie scolaire ne lit rien ; le
//! témoin n'entre ni dans la vue de sa famille ni dans sa chronologie ; comptabilité et infirmerie n'ouvrent pas
//! la file. Puis les garanties : clôture impossible tant qu'un élève n'a pas sa suite, texte famille refusé s'il
//! nomme un autre élève, journal en ajout seul, événements dans la transaction, fusion sans double compte, RLS
//! stricte. Chaque test travaille dans un **établissement supplémentaire** (`seed_supplementaire`).

use super::*;
use crate::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree};
use chrono::{Duration, Utc};
use ent_auth::Action;
use ent_discipline::{
    Gravite, LieuType, NatureSuite, Origine, Precision, RoleImplique, SensObservation,
};
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_brain_p0();
    })
    .await;
    Some(ent)
}

fn eleve(e: Uuid, role: RoleImplique) -> PersonneDeclaree {
    PersonneDeclaree {
        eleve_id: Some(e),
        personne_id: None,
        externe: None,
        role,
        anonymat_motif: None,
    }
}

const FAITS: &str =
    "Bousculade dans la cour à la récréation, propos blessants entendus par un surveillant.";

fn declaration(cast: &LaboCast, personnes: Vec<PersonneDeclaree>) -> DeclarerIncidentD1 {
    DeclarerIncidentD1 {
        etablissement_id: cast.etablissement_id,
        survenu_le: Utc::now() - Duration::hours(1),
        precision: Precision::Heure,
        lieu_type: LieuType::Cour,
        lieu_texte: None,
        seance_ref: None,
        faits_internes: FAITS.into(),
        mesures_immediates: None,
        gravite: Gravite::Ordinaire,
        categories: vec![],
        personnes,
        origine: Origine::Ecran,
    }
}

/// Un troisième élève de l'établissement, ni Léa ni Tom (le témoin).
fn troisieme(cast: &LaboCast) -> &LaboEleve {
    cast.eleves
        .iter()
        .find(|e| e.id != cast.eleve_lea_id && e.id != cast.eleve_tom_id)
        .expect("un troisième élève")
}

async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn titres_chronologie(
    ent: &PgEnt,
    cast: &LaboCast,
    acteur: Uuid,
    role: &str,
    eleve: Uuid,
) -> Vec<String> {
    ent.chronologie_eleve_for_actor(cast.etablissement_id, acteur, role, eleve, 500)
        .await
        .map(|v| v.into_iter().map(|e| e.titre).collect())
        .unwrap_or_default()
}

// ─── T1. Incident à plusieurs personnes : qui voit quoi, de la déclaration à la clôture ───────────────────

#[tokio::test]
async fn d1_incident_plusieurs_personnes_qui_voit_quoi() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let temoin = troisieme(&cast);
    let cpe = (cast.cpe.user_id, "cpe");

    let inc = ent
        .discipline_declarer_incident_for_actor(
            cpe.0,
            cpe.1,
            declaration(
                &cast,
                vec![
                    eleve(lea, RoleImplique::AuteurPresume),
                    eleve(tom, RoleImplique::Victime),
                    eleve(temoin.id, RoleImplique::Temoin),
                ],
            ),
        )
        .await
        .expect("déclaration");
    assert!(inc.numero.starts_with("INC-"), "{}", inc.numero);

    // Événements dans la transaction : déclaration + un rattachement par élève qui entre au dossier (pas le témoin).
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.incident_declare'", inc.id).await,
        1
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.eleve_concerne'", inc.id).await,
        2,
        "le témoin n'a pas d'événement rattaché à son dossier"
    );

    // La file : CPE oui ; comptabilité, infirmerie, parent non.
    assert!(ent
        .discipline_file_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .iter()
        .any(|l| l.id == inc.id));
    assert!(ent
        .discipline_file_for_actor(etab, cast.compta.user_id, "compta")
        .await
        .is_err());
    if let Some(inf) = cast.infirmieres.first() {
        assert!(ent
            .discipline_incident_for_actor(etab, inf.user_id, inf.role.as_str(), inc.id)
            .await
            .is_err());
    }
    assert!(ent
        .discipline_incident_for_actor(etab, cast.parent_lea.user_id, "parent", inc.id)
        .await
        .is_err());

    // Texte famille : refusé s'il nomme la victime, accepté neutre.
    let tom_eleve = cast.eleves.iter().find(|e| e.id == tom).expect("tom");
    let vue = ent
        .discipline_incident_for_actor(etab, cpe.0, cpe.1, inc.id)
        .await
        .unwrap();
    let iid = |e: Uuid| {
        vue.impliques
            .iter()
            .find(|i| i.eleve_id == Some(e))
            .map(|i| i.id)
            .unwrap()
    };
    let nommant = format!("Votre enfant a bousculé {} dans la cour.", tom_eleve.prenom);
    assert!(ent
        .discipline_rediger_texte_famille_for_actor(
            etab,
            cpe.0,
            cpe.1,
            inc.id,
            Some(iid(lea)),
            &nommant
        )
        .await
        .is_err());
    let neutre = "Votre enfant a été mis en cause dans une bousculade à la récréation.";
    ent.discipline_rediger_texte_famille_for_actor(
        etab,
        cpe.0,
        cpe.1,
        inc.id,
        Some(iid(lea)),
        neutre,
    )
    .await
    .expect("texte neutre");

    // Clôture refusée tant que l'auteur et la victime n'ont pas chacun leur suite.
    ent.discipline_prendre_en_charge_for_actor(etab, cpe.0, cpe.1, inc.id, None)
        .await
        .expect("prise en charge");
    assert!(matches!(
        ent.discipline_clore_incident_for_actor(etab, cpe.0, cpe.1, inc.id)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Une suite « protection » n'est pas admise pour l'auteur présumé ; une procédure est réservée à la direction.
    assert!(ent
        .discipline_decider_suite_for_actor(
            etab,
            cpe.0,
            cpe.1,
            iid(lea),
            NatureSuite::Protection,
            None,
            None
        )
        .await
        .is_err());
    assert!(ent
        .discipline_decider_suite_for_actor(
            etab,
            cpe.0,
            cpe.1,
            iid(lea),
            NatureSuite::Procedure,
            None,
            None
        )
        .await
        .is_err());
    ent.discipline_decider_suite_for_actor(
        etab,
        cpe.0,
        cpe.1,
        iid(lea),
        NatureSuite::Punition,
        None,
        None,
    )
    .await
    .expect("suite auteur");
    ent.discipline_decider_suite_for_actor(
        etab,
        cpe.0,
        cpe.1,
        iid(tom),
        NatureSuite::Entretien,
        None,
        None,
    )
    .await
    .expect("suite victime");
    ent.discipline_clore_incident_for_actor(etab, cpe.0, cpe.1, inc.id)
        .await
        .expect("clôture");

    // Famille de l'auteur : son enfant seulement, le texte rédigé pour elle, jamais le texte interne.
    let faits = ent
        .discipline_faits_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .expect("famille Léa");
    let f = faits
        .iter()
        .find(|f| f.incident_id == inc.id)
        .expect("le fait de Léa");
    assert_eq!(f.place, "mis en cause");
    assert_eq!(f.texte.as_deref(), Some(neutre));
    assert_eq!(f.etat, "Traité");
    let json = serde_json::to_string(&faits).unwrap();
    assert!(
        !json.contains("Bousculade dans la cour"),
        "texte interne servi à la famille"
    );
    assert!(
        !json.contains(&tom_eleve.prenom),
        "nom d'un autre élève servi à la famille"
    );
    // Famille privée de vie scolaire (`peut_voir_vs = false`) : rien.
    assert!(ent
        .discipline_faits_famille_for_actor(etab, cast.parent_tom.user_id, "parent", tom)
        .await
        .is_err());
    // Famille du témoin : le fait n'existe pas pour elle.
    if let Ok(v) = ent
        .discipline_faits_famille_for_actor(etab, temoin.parent.user_id, "parent", temoin.id)
        .await
    {
        assert!(
            v.iter().all(|f| f.incident_id != inc.id),
            "le témoin est montré à sa famille"
        );
    }

    // Chronologie neutre : « Fait de vie scolaire » pour l'auteur ; rien pour le témoin.
    let titres = titres_chronologie(&ent, &cast, cpe.0, cpe.1, lea).await;
    assert!(
        titres.iter().any(|t| t == "Fait de vie scolaire"),
        "{titres:?}"
    );
    let titres = titres_chronologie(&ent, &cast, cpe.0, cpe.1, temoin.id).await;
    assert!(
        !titres.iter().any(|t| t == "Fait de vie scolaire"),
        "le témoin a l'incident dans sa chronologie"
    );

    // Retour au déclarant : l'état et la suite en un mot, sans nom ni nombre d'élèves.
    let retours = ent
        .discipline_mes_declarations_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    let r = retours
        .iter()
        .find(|r| r.incident_id == inc.id)
        .expect("retour");
    assert_eq!(r.suites, vec!["entretien ou observation", "punition"]);
    assert!(r.termine_le.is_some());

    // Journal en ajout seul, incident clos figé.
    assert!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_journal WHERE objet_id = $1",
            inc.id
        )
        .await
            >= 3
    );
    assert!(
        sqlx::query("UPDATE ent_dis_journal SET action = 'falsifie' WHERE objet_id = $1")
            .bind(inc.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_dis_journal WHERE objet_id = $1")
            .bind(inc.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_dis_incident SET faits_internes = 'réécrit' WHERE id = $1")
            .bind(inc.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(ent
        .discipline_ajouter_personne_for_actor(
            etab,
            cpe.0,
            cpe.1,
            inc.id,
            eleve(temoin.id, RoleImplique::Implique)
        )
        .await
        .is_err());
}

// ─── T2. Fusion : le fait n'est compté qu'une fois ─────────────────────────────────────────────────────

#[tokio::test]
async fn d1_fusion_un_seul_fait_pour_la_famille() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let cpe = (cast.cpe.user_id, "cpe");
    let a = ent
        .discipline_declarer_incident_for_actor(
            cpe.0,
            cpe.1,
            declaration(&cast, vec![eleve(lea, RoleImplique::AuteurPresume)]),
        )
        .await
        .unwrap();
    let b = ent
        .discipline_declarer_incident_for_actor(
            cpe.0,
            cpe.1,
            declaration(&cast, vec![eleve(lea, RoleImplique::AuteurPresume)]),
        )
        .await
        .unwrap();
    assert!(
        ent.discipline_fusionner_incidents_for_actor(etab, cpe.0, cpe.1, a.id, a.id)
            .await
            .is_err(),
        "fusion sur soi"
    );
    ent.discipline_fusionner_incidents_for_actor(etab, cpe.0, cpe.1, b.id, a.id)
        .await
        .expect("fusion");
    // Contre-revue D1-D2 (E1) : la famille ne voit le fait qu'une fois un texte rédigé pour elle.
    ent.discipline_rediger_texte_famille_for_actor(
        etab,
        cpe.0,
        cpe.1,
        a.id,
        None,
        "Un incident est survenu à la récréation ; la vie scolaire vous en informe.",
    )
    .await
    .expect("texte famille commun");
    let vue = ent
        .discipline_incident_for_actor(etab, cpe.0, cpe.1, b.id)
        .await
        .unwrap();
    assert_eq!(vue.etat, "fusionne");
    assert_eq!(vue.fusionne_dans, Some(a.id));
    assert!(!ent
        .discipline_file_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .iter()
        .any(|l| l.id == b.id));
    let faits = ent
        .discipline_faits_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap();
    assert_eq!(
        faits
            .iter()
            .filter(|f| f.incident_id == a.id || f.incident_id == b.id)
            .count(),
        1
    );
    let titres = titres_chronologie(&ent, &cast, cpe.0, cpe.1, lea).await;
    assert_eq!(
        titres
            .iter()
            .filter(|t| *t == "Fait de vie scolaire")
            .count(),
        1,
        "{titres:?}"
    );
}

// ─── T2 bis. Contre-revue D1-D2 (E1) : rien ne part vers la famille à la déclaration ─────────────────────────

/// Un fait déclaré (ici avec la catégorie « harcèlement », dont la famille de l'auteur présumé ne doit rien savoir
/// avant l'information prévue, §15) n'apparaît ni dans la vue famille ni dans la chronologie lue par la famille tant
/// que la vie scolaire n'a pas rédigé de texte pour elle (§8.1 : « rien vers les familles » à la saisie). Le
/// personnel, lui, le voit dès la déclaration.
#[tokio::test]
async fn d1_famille_ne_voit_le_fait_qu_apres_un_texte_redige_pour_elle() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let cpe = (cast.cpe.user_id, "cpe");
    let parent = cast.parent_lea.user_id;
    let harcelement = ent
        .discipline_categories_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.code_scolia == "harcelement")
        .expect("catégorie harcèlement amorcée")
        .id;
    async fn chrono_famille(ent: &PgEnt, cast: &LaboCast, parent: Uuid, lea: Uuid) -> usize {
        ent.chronologie_eleve_for_actor(cast.etablissement_id, parent, "parent", lea, 500)
            .await
            .expect("chronologie lue par la famille")
            .iter()
            .filter(|e| e.titre == "Fait de vie scolaire")
            .count()
    }
    let avant = chrono_famille(&ent, &cast, parent, lea).await;
    let mut d = declaration(
        &cast,
        vec![
            eleve(lea, RoleImplique::AuteurPresume),
            eleve(tom, RoleImplique::Victime),
        ],
    );
    d.categories = vec![harcelement];
    let inc = ent
        .discipline_declarer_incident_for_actor(cpe.0, cpe.1, d)
        .await
        .expect("déclaration");
    // Le personnel voit le fait tout de suite.
    let titres = titres_chronologie(&ent, &cast, cpe.0, cpe.1, lea).await;
    assert!(
        titres.iter().any(|t| t == "Fait de vie scolaire"),
        "{titres:?}"
    );
    // La famille, rien : ni vue, ni chronologie.
    let faits = ent
        .discipline_faits_famille_for_actor(etab, parent, "parent", lea)
        .await
        .expect("vue famille");
    assert!(
        faits.iter().all(|f| f.incident_id != inc.id),
        "fait montré à la famille dès la déclaration"
    );
    assert_eq!(
        chrono_famille(&ent, &cast, parent, lea).await,
        avant,
        "fait dans la chronologie de la famille dès la déclaration"
    );
    // La vie scolaire rédige le texte de Léa : le fait apparaît, avec ce texte.
    let vue = ent
        .discipline_incident_for_actor(etab, cpe.0, cpe.1, inc.id)
        .await
        .unwrap();
    let iid = vue
        .impliques
        .iter()
        .find(|m| m.eleve_id == Some(lea))
        .unwrap()
        .id;
    let texte =
        "Votre enfant est mis en cause dans un fait signalé à la vie scolaire, qui vous recevra.";
    ent.discipline_rediger_texte_famille_for_actor(etab, cpe.0, cpe.1, inc.id, Some(iid), texte)
        .await
        .expect("texte famille");
    let faits = ent
        .discipline_faits_famille_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap();
    let f = faits
        .iter()
        .find(|f| f.incident_id == inc.id)
        .expect("fait visible après le texte");
    assert_eq!(f.texte.as_deref(), Some(texte));
    assert_eq!(chrono_famille(&ent, &cast, parent, lea).await, avant + 1);
}

// ─── T3. Observations : portée du professeur, retrait ──────────────────────────────────────────────────

#[tokio::test]
async fn d1_observations_portee_et_retrait() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let prof = cast.prof.user_id;
    let mut a_lui = None;
    let mut hors = None;
    for e in &cast.eleves {
        if ent
            .autoriser_eleve(etab, prof, "prof", Action::DisciplineObserver, e.id)
            .await
            .unwrap()
        {
            a_lui.get_or_insert(e.id);
        } else {
            hors.get_or_insert(e.id);
        }
    }
    let Some(a_lui) = a_lui else {
        return eprintln!("labo : le professeur n'a aucun élève");
    };
    let obs = ent
        .discipline_observer_for_actor(
            etab,
            prof,
            "prof",
            &[a_lui],
            SensObservation::Negative,
            None,
            "Bavardages répétés.",
            Some(false),
            None,
            Origine::Ecran,
        )
        .await
        .expect("observation");
    assert_eq!(obs.len(), 1);
    if let Some(hors) = hors {
        assert!(ent
            .discipline_observer_for_actor(
                etab,
                prof,
                "prof",
                &[hors],
                SensObservation::Negative,
                None,
                "x",
                None,
                None,
                Origine::Ecran
            )
            .await
            .is_err());
    }
    assert!(ent
        .discipline_observer_for_actor(
            etab,
            cast.compta.user_id,
            "compta",
            &[a_lui],
            SensObservation::Negative,
            None,
            "x",
            None,
            None,
            Origine::Ecran
        )
        .await
        .is_err());
    let titres = titres_chronologie(&ent, &cast, cast.cpe.user_id, "cpe", a_lui).await;
    assert!(titres.iter().any(|t| t == "Observation"), "{titres:?}");
    ent.discipline_retirer_observation_for_actor(etab, prof, "prof", obs[0].id)
        .await
        .expect("retrait");
    let titres = titres_chronologie(&ent, &cast, cast.cpe.user_id, "cpe", a_lui).await;
    assert!(
        !titres.iter().any(|t| t == "Observation"),
        "observation retirée encore en chronologie"
    );
    assert!(sqlx::query("DELETE FROM ent_dis_observation WHERE id = $1")
        .bind(obs[0].id)
        .execute(ent.pool_verif())
        .await
        .is_err());
}

// ─── T5. RLS stricte sur les tables de la brique ────────────────────────────────────────────────────────

#[tokio::test]
async fn d1_rls_stricte_tables_de_la_brique() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let (_proprietaire, strict) = crate::tests_rls_stricte::proprietaire_et_strict(&url).await;
    let a = crate::tests_rls_stricte::seed_supplementaire(&strict).await;
    let b = crate::tests_rls_stricte::seed_supplementaire(&strict).await;
    let inc = strict
        .discipline_declarer_incident_for_actor(
            a.cpe.user_id,
            "cpe",
            declaration(&a, vec![eleve(a.eleve_lea_id, RoleImplique::AuteurPresume)]),
        )
        .await
        .expect("déclaration sous rôle strict");
    let obs = strict
        .discipline_observer_for_actor(
            a.etablissement_id,
            a.cpe.user_id,
            "cpe",
            &[a.eleve_lea_id],
            SensObservation::Positive,
            None,
            "Bravo.",
            None,
            None,
            Origine::Ecran,
        )
        .await
        .expect("observation sous rôle strict");
    for (table, col, cible) in [
        ("ent_dis_incident", "id", inc.id),
        ("ent_dis_implique", "incident_id", inc.id),
        ("ent_dis_journal", "objet_id", inc.id),
        ("ent_dis_observation", "id", obs[0].id),
    ] {
        for (etab, attendu) in [(b.etablissement_id, false), (a.etablissement_id, true)] {
            let mut tx = crate::tenant_tx::TenantTx::begin(strict.pool(), etab)
                .await
                .unwrap();
            let n: i64 =
                sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE {col} = $1"))
                    .bind(cible)
                    .fetch_one(&mut *tx)
                    .await
                    .unwrap();
            assert_eq!(n > 0, attendu, "{table} depuis {etab}");
        }
    }
    // Lecture depuis l'autre établissement : même réponse qu'une référence inexistante.
    assert!(strict
        .discipline_incident_for_actor(b.etablissement_id, b.cpe.user_id, "cpe", inc.id)
        .await
        .is_err());
}

/// DI04 : un incident grave prévient la direction et les CPE, jamais le déclarant, sans détail.
#[tokio::test]
async fn d1_incident_grave_previent_la_direction() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let mut d = declaration(
        &cast,
        vec![eleve(cast.eleve_lea_id, RoleImplique::AuteurPresume)],
    );
    d.gravite = Gravite::Immediate;
    let inc = ent
        .discipline_declarer_incident_for_actor(cast.cpe.user_id, "cpe", d)
        .await
        .expect("déclaration");
    let n = "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'discipline.incident_grave'";
    assert_eq!(compter(&ent, n, cast.direction.user_id).await, 1);
    assert_eq!(compter(&ent, n, cast.cpe.user_id).await, 0, "le déclarant");
    assert_eq!(compter(&ent, n, cast.parent_lea.user_id).await, 0);
    let _ = inc;
}
