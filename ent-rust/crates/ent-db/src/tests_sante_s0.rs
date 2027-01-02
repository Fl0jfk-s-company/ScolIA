//! Socle 34 santé, lot S0 « correctifs urgents » (34_SANTE.md §2.2, §16.2) contre la base locale de test (feature
//! `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.
//!
//! Matrice « qui voit quoi » : direction, administrateur, secrétariat, CPE, professeur, parent sans autorité, parent
//! visé par une interdiction, parents d'un élève majeur. Les textes `S0-*` sont des sentinelles : ils sont saisis dans
//! les champs de santé et ne doivent apparaître nulle part hors du cercle de soins.

use super::*;
use crate::accompagnement::OuvrirDispositif;
use crate::outbox::ConfigDistribution;
use crate::sante_acc::{ClorePassage, NouveauPassage};
use crate::tests_formulaires_fo0::{parent_en_plus, retirer_parent};
use chrono::Duration;
use domain_eleve::{today_utc, PoserDispenseVs, UpsertFicheSante, UpsertPai};
use ent_auth::{modele_par_defaut, Action, Role};
use uuid::Uuid;

const S0_MOTIF: &str = "S0-motif-asthme-severe";
const S0_MESURES: &str = "S0-mesures-ventoline-sac";
const S0_NOTE: &str = "S0-note-interne-medecin";
const S0_ALLERGIE: &str = "S0-allergie-kiwi";
const S0_SOINS: &str = "S0-soins-poche-de-glace";
const S0_DISPENSE: &str = "S0-dispense-fracture-poignet";
const S0_DISPOSITIF: &str = "S0-pps-troubles-du-spectre";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {
    })
    .await;
    ent.activer_module_sante_test(cast.etablissement_id).await;
    Some((ent, cast))
}

fn inf(cast: &LaboCast) -> (Uuid, &'static str) {
    (cast.infirmieres[0].user_id, Role::Infirmerie.as_str())
}

/// Les profils non soignants de l'établissement, avec leur compte de labo.
fn non_soignants(cast: &LaboCast) -> Vec<(Uuid, &'static str)> {
    vec![
        (cast.admin.user_id, Role::Admin.as_str()),
        (cast.direction.user_id, Role::Direction.as_str()),
        (cast.administratif.user_id, Role::Administratif.as_str()),
        (cast.cpe.user_id, Role::Cpe.as_str()),
        (cast.prof.user_id, Role::Prof.as_str()),
    ]
}

fn pai(cast: &LaboCast, eleve: Uuid) -> UpsertPai {
    UpsertPai {
        etablissement_id: cast.etablissement_id,
        eleve_id: eleve,
        motif: S0_MOTIF.into(),
        mesures_accueil: S0_MESURES.into(),
        protocole_urgence: "Appeler le 15".into(),
        note_interne: S0_NOTE.into(),
        date_debut: today_utc(),
        date_fin: None,
        actif: true,
        actor_user_id: cast.infirmieres[0].user_id,
    }
}

fn fiche(cast: &LaboCast, eleve: Uuid) -> UpsertFicheSante {
    UpsertFicheSante {
        etablissement_id: cast.etablissement_id,
        eleve_id: eleve,
        allergies: S0_ALLERGIE.into(),
        traitements: String::new(),
        contre_indications: String::new(),
        pai_actif: true,
        medecin_nom: None,
        urgence_tel: None,
        note_confidentielle: S0_NOTE.into(),
        actor_user_id: cast.infirmieres[0].user_id,
    }
}

fn passage(cast: &LaboCast, eleve: Uuid, informer: bool) -> NouveauPassage {
    NouveauPassage {
        etablissement_id: cast.etablissement_id,
        eleve_id: eleve,
        jour: today_utc(),
        heure_arrivee: None,
        motif: "soins".into(),
        note_soins: S0_NOTE.into(),
        soins: S0_SOINS.into(),
        visible_famille: true,
        issue: "non_renseignee".into(),
        informer_famille: informer,
    }
}

async fn distribuer(ent: &PgEnt, etab: Uuid) {
    ent.distributeur(ConfigDistribution {
        taille_lot: 100,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    })
    .distribuer_tout()
    .await
    .unwrap();
}

/// Tout ce que la famille peut tenter de lire de la santé d'un élève : `true` si au moins une lecture passe.
async fn famille_lit_quelque_chose(ent: &PgEnt, etab: Uuid, parent: Uuid, eleve: Uuid) -> bool {
    ent.get_fiche_sante_for_actor(etab, parent, "parent", eleve).await.is_ok()
        || ent.get_pai_for_actor(etab, parent, "parent", eleve).await.is_ok()
        || ent.list_pai_pieces_for_actor(etab, parent, "parent", eleve).await.is_ok()
        || ent.resume_fiche_sante_pdf_for_actor(etab, parent, "parent", eleve).await.is_ok()
        || ent.passages_sante_for_actor(etab, parent, "parent", Some(eleve), None).await.is_ok()
}

#[test]
fn s0_modele_par_defaut_tient_le_secret_medical() {
    let sante = [Action::SanteLire, Action::SanteSaisir, Action::PsyLire, Action::PsySaisir, Action::DocumentsLireSante];
    for r in [Role::Admin, Role::Direction, Role::Administratif, Role::Cpe, Role::Prof, Role::Compta] {
        let m = modele_par_defaut(r);
        for a in sante {
            assert!(!m.iter().any(|(x, _)| *x == a), "{r:?} ne doit pas détenir {a:?} (SD-01, SD-05)");
        }
    }
    for r in [Role::Admin, Role::Administratif] {
        let m = modele_par_defaut(r);
        for a in [Action::ContraintesLire, Action::SanteUrgenceLire] {
            assert!(!m.iter().any(|(x, _)| *x == a), "{r:?} ne doit pas détenir {a:?} (SD-17)");
        }
    }
    let infirmerie = modele_par_defaut(Role::Infirmerie);
    assert!(infirmerie.iter().any(|(a, _)| *a == Action::SanteLire));
    assert!(infirmerie.iter().any(|(a, _)| *a == Action::DocumentsLireSante));
    assert!(modele_par_defaut(Role::Psy).iter().any(|(a, _)| *a == Action::PsyLire));
    // La direction et la vie scolaire gardent la fiche d'urgence minimale (sorties) et les contraintes publiées.
    for r in [Role::Direction, Role::Cpe] {
        assert!(modele_par_defaut(r).iter().any(|(a, _)| *a == Action::SanteUrgenceLire), "{r:?}");
    }
}

#[tokio::test]
async fn s0_aucun_profil_non_soignant_ne_lit_la_sante() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (i, ri) = inf(&cast);
    ent.upsert_fiche_sante_for_actor(ri, fiche(&cast, lea)).await.unwrap();
    ent.enregistrer_pai_for_actor(ri, pai(&cast, lea), None).await.unwrap();
    ent.enregistrer_passage_for_actor(i, ri, passage(&cast, lea, false)).await.unwrap();
    // L'infirmerie lit tout.
    assert!(ent.get_fiche_sante_for_actor(etab, i, ri, lea).await.unwrap().is_some());
    assert!(ent.resume_fiche_sante_pdf_for_actor(etab, i, ri, lea).await.is_ok());

    for (u, r) in non_soignants(&cast) {
        assert!(ent.get_fiche_sante_for_actor(etab, u, r, lea).await.is_err(), "{r} lit la fiche santé");
        assert!(ent.get_pai_for_actor(etab, u, r, lea).await.is_err(), "{r} lit le PAI complet");
        assert!(ent.list_pai_pieces_for_actor(etab, u, r, lea).await.is_err(), "{r} liste les ordonnances");
        assert!(ent.resume_fiche_sante_pdf_for_actor(etab, u, r, lea).await.is_err(), "{r} télécharge le résumé santé");
        assert!(ent.passages_sante_for_actor(etab, u, r, Some(lea), None).await.is_err(), "{r} lit les passages");
        assert!(ent.passages_sante_for_actor(etab, u, r, None, None).await.is_err(), "{r} lit le tableau du jour");
        assert!(ent.list_passages_infirmerie_for_actor(etab, u, r, Some(lea), None).await.is_err(), "{r} lit les passages (ancienne route)");
        assert!(ent.upsert_fiche_sante_for_actor(r, UpsertFicheSante { actor_user_id: u, ..fiche(&cast, lea) }).await.is_err(), "{r} écrit la fiche");
        if r != "direction" {
            assert!(ent.pai_complet_for_actor(etab, u, r, lea).await.is_err(), "{r} lit le PAI");
        }
    }

    // La direction lit la vue d'organisation du PAI (mesures, conduite à tenir) sans motif ni note, et signe sa partie.
    let (d, rd) = (cast.direction.user_id, "direction");
    let org = ent.pai_complet_for_actor(etab, d, rd, lea).await.unwrap().unwrap();
    assert!(org.pai.motif.is_empty() && org.pai.note_interne.is_empty(), "vue d'organisation sans motif ni note");
    assert_eq!(org.pai.mesures_accueil, S0_MESURES);
    let signe = ent.signer_pai_for_actor(etab, d, rd, lea, "chef_etablissement", Some("Mme la principale")).await.unwrap();
    assert!(signe.signatures.iter().any(|s| s.partie == "chef_etablissement"));
    assert!(signe.pai.motif.is_empty() && signe.pai.note_interne.is_empty());
    // L'administrateur technique ne signe pas pour le chef d'établissement, ni l'infirmière.
    let (a, ra) = (cast.admin.user_id, "admin");
    assert!(ent.signer_pai_for_actor(etab, a, ra, lea, "chef_etablissement", Some("Admin")).await.is_err());
    assert!(ent.signer_pai_for_actor(etab, i, ri, lea, "chef_etablissement", Some("Infirmière")).await.is_err());
    // La vue d'organisation est tracée.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND eleve_id = $2 AND categorie = 'pai_organisation'",
    )
    .bind(etab)
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(n >= 1, "consultation de la vue d'organisation tracée");
}

#[tokio::test]
async fn s0_familles_sans_autorite_interdites_ou_d_un_majeur_ne_lisent_rien() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (i, ri) = inf(&cast);
    let (d, _) = (cast.direction.user_id, "direction");
    ent.upsert_fiche_sante_for_actor(ri, fiche(&cast, lea)).await.unwrap();
    ent.enregistrer_pai_for_actor(ri, pai(&cast, lea), None).await.unwrap();
    let titulaire = cast.parent_lea.user_id;
    assert!(ent.get_fiche_sante_for_actor(etab, titulaire, "parent", lea).await.unwrap().is_some(), "le titulaire lit");

    // 1. Parent sans autorité parentale : rien, ni lecture, ni écriture, ni signature, ni dépôt.
    let sans = parent_en_plus(&ent, etab, lea, false, false).await;
    assert!(!famille_lit_quelque_chose(&ent, etab, sans, lea).await, "parent sans autorité");
    assert!(ent.signer_pai_for_actor(etab, sans, "parent", lea, "famille", None).await.is_err());
    assert!(ent
        .upsert_fiche_sante_for_actor("parent", UpsertFicheSante { actor_user_id: sans, ..fiche(&cast, lea) })
        .await
        .is_err());

    // 2. Titulaire visé par une interdiction (de communication) : plus rien ; levée : l'accès revient.
    let avec = parent_en_plus(&ent, etab, lea, true, false).await;
    assert!(famille_lit_quelque_chose(&ent, etab, avec, lea).await, "un second titulaire lit");
    let (personne,): (Uuid,) = sqlx::query_as(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3",
    )
    .bind(etab)
    .bind(avec)
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let interdiction = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4, ARRAY['communication'], 'ordonnance_protection', 's0-test', ent_aujourdhui_etab($2) - 1, $5)",
    )
    .bind(interdiction)
    .bind(etab)
    .bind(lea)
    .bind(personne)
    .bind(d)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(!famille_lit_quelque_chose(&ent, etab, avec, lea).await, "parent visé par une interdiction");
    assert!(ent.signer_pai_for_actor(etab, avec, "parent", lea, "famille", None).await.is_err());

    // 3. L'avis de santé ne part ni au parent sans autorité ni au parent interdit ; le titulaire le reçoit, neutre.
    ent.enregistrer_passage_for_actor(i, ri, passage(&cast, lea, true)).await.unwrap();
    distribuer(&ent, etab).await;
    let avis = |u: Uuid| {
        let ent = &ent;
        async move {
            ent.mes_notifications(etab, u, 100)
                .await
                .unwrap()
                .into_iter()
                .filter(|n| n.kind == "infirmerie_passage")
                .collect::<Vec<_>>()
        }
    };
    let recu = avis(titulaire).await;
    assert!(!recu.is_empty(), "le titulaire est informé");
    for n in &recu {
        for mot in ["infirmerie", "santé", "soins", "S0-"] {
            assert!(!n.titre.contains(mot) && !n.corps.contains(mot), "« {mot} » dans l'avis");
        }
    }
    assert!(avis(sans).await.is_empty(), "avis au parent sans autorité");
    assert!(avis(avec).await.is_empty(), "avis au parent visé par une interdiction");
    sqlx::query("UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(interdiction)
        .bind(d)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(famille_lit_quelque_chose(&ent, etab, avec, lea).await, "interdiction levée : l'accès revient");

    // 4. Élève traité en majeur (ici : émancipé, même règle que la majorité) : ses parents ne lisent plus rien.
    let capacite = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_capacite (id, etablissement_id, eleve_id, nature, du, piece_document_id)
         VALUES ($1, $2, $3, 'emancipation', ent_aujourdhui_etab($2) - 1, $4)",
    )
    .bind(capacite)
    .bind(etab)
    .bind(lea)
    .bind(Uuid::new_v4())
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(!famille_lit_quelque_chose(&ent, etab, titulaire, lea).await, "parents d'un élève majeur");
    sqlx::query("UPDATE ent_eleve_capacite SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(capacite)
        .bind(d)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(famille_lit_quelque_chose(&ent, etab, titulaire, lea).await, "mesure levée : l'accès revient");
    retirer_parent(&ent, etab, sans).await;
    retirer_parent(&ent, etab, avec).await;
}

#[tokio::test]
async fn s0_avis_de_passage_d_un_eleve_majeur() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (i, ri) = inf(&cast);
    // Léa émancipée (même règle que la majorité), sans compte élève : personne n'est joignable, rien n'est marqué.
    let capacite = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_capacite (id, etablissement_id, eleve_id, nature, du, piece_document_id)
         VALUES ($1, $2, $3, 'emancipation', ent_aujourdhui_etab($2) - 1, $4)",
    )
    .bind(capacite)
    .bind(etab)
    .bind(lea)
    .bind(Uuid::new_v4())
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let ancien: Option<(Uuid,)> = sqlx::query_as("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(lea)
        .fetch_optional(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let p = ent.enregistrer_passage_for_actor(i, ri, passage(&cast, lea, true)).await.unwrap();
    assert!(p.personne_a_aviser && p.avises.is_empty());
    assert_ne!(p.famille_information, "informee");
    // Avec un compte élève : lui seul est avisé, et il est nommé.
    let compte = match ancien {
        Some((u,)) => u,
        None => crate::tests_voyages_v0a::compte(&ent, etab, "eleve").await,
    };
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)")
        .bind(etab)
        .bind(lea)
        .bind(compte)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let p = ent.informer_famille_passage_for_actor(etab, i, ri, p.id).await.unwrap();
    assert_eq!(p.famille_information, "informee");
    assert_eq!(p.avises.len(), 1);
    distribuer(&ent, etab).await;
    let recus = ent.mes_notifications(etab, compte, 100).await.unwrap();
    assert!(recus.iter().any(|n| n.kind == "infirmerie_passage"), "l'élève majeur est avisé");
    // Remise en état de la base de test partagée.
    sqlx::query("UPDATE ent_eleve_capacite SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(capacite)
        .bind(cast.direction.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    if ancien.is_none() {
        sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
            .bind(etab)
            .bind(lea)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
}

/// Avis servi par la brique : un seul avis par passage, et un élève sorti n'empêche pas d'enregistrer le passage.
#[tokio::test]
async fn s0_avis_par_la_brique_une_seule_fois_et_jamais_bloquant() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (i, ri) = inf(&cast);
    crate::tests_notifications_n1::basculer(&ent, etab, crate::ntf::catalogue::PASSAGE_INFIRMERIE.code).await;
    let p = ent.enregistrer_passage_for_actor(i, ri, passage(&cast, lea, true)).await.unwrap();
    assert!(!p.avises.is_empty() && !p.personne_a_aviser);
    distribuer(&ent, etab).await;
    let avis = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_ntf_avis WHERE etablissement_id = $1 AND eleve_id = $2 AND nature = $3")
            .bind(etab)
            .bind(lea)
            .bind(crate::ntf::catalogue::PASSAGE_INFIRMERIE.code)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
    };
    assert_eq!(avis().await, 1, "le consommateur n'ajoute pas un second avis");
    sqlx::query("INSERT INTO eleve_diffusion_coupee (etablissement_id, eleve_id) VALUES ($1, $2)")
        .bind(etab)
        .bind(lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let p = ent.enregistrer_passage_for_actor(i, ri, passage(&cast, lea, true)).await.expect("passage enregistré");
    assert!(p.personne_a_aviser && p.avises.is_empty());
    assert_eq!(avis().await, 1);
}

#[tokio::test]
async fn s0_passage_cloture_une_fois_et_corrections_tracees() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (i, ri) = inf(&cast);
    let p = ent.enregistrer_passage_for_actor(i, ri, passage(&cast, lea, false)).await.unwrap();
    assert!(!p.visible_famille, "visible_famille forcé à faux");
    let clore = |issue: &str| ClorePassage {
        etablissement_id: etab,
        passage_id: p.id,
        heure_sortie: chrono::NaiveTime::from_hms_opt(10, 30, 0),
        issue: issue.into(),
        soins: Some("S0-soins-cloture".into()),
        recupere_par_personne_id: None,
    };
    ent.cloturer_passage_for_actor(i, ri, clore("retour_classe")).await.unwrap();
    // Deuxième clôture : refusée, rien n'est écrasé.
    assert!(matches!(
        ent.cloturer_passage_for_actor(i, ri, clore("repos_infirmerie")).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Réécriture directe en base : refusée par le déclencheur.
    assert!(sqlx::query("UPDATE ent_infirmerie_passage SET issue = 'repos_infirmerie' WHERE id = $1")
        .bind(p.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query("UPDATE ent_infirmerie_passage SET cloture_le = NULL WHERE id = $1")
        .bind(p.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // L'avis de la famille reste possible après la clôture.
    assert!(ent.informer_famille_passage_for_actor(etab, i, ri, p.id).await.is_ok());

    // Correction : motivée, réservée au personnel de santé, jamais vers le renvoi au domicile.
    assert!(ent.corriger_passage_for_actor(etab, i, ri, p.id, "soins", "S0-soins-corriges", "oui").await.is_err());
    assert!(ent
        .corriger_passage_for_actor(etab, i, ri, p.id, "issue", "renvoi_domicile", "erreur de saisie")
        .await
        .is_err());
    let (d, rd) = (cast.direction.user_id, "direction");
    assert!(ent
        .corriger_passage_for_actor(etab, d, rd, p.id, "issue", "repos_infirmerie", "erreur de saisie")
        .await
        .is_err());
    ent.corriger_passage_for_actor(etab, i, ri, p.id, "soins", "S0-soins-corriges", "erreur de saisie des soins")
        .await
        .unwrap();
    ent.corriger_passage_for_actor(etab, i, ri, p.id, "issue", "repos_infirmerie", "repos prolongé, erreur")
        .await
        .unwrap();
    let lus = ent.passages_sante_for_actor(etab, i, ri, Some(lea), None).await.unwrap();
    let lu = lus.iter().find(|x| x.id == p.id).unwrap();
    assert_eq!(lu.soins, "S0-soins-corriges");
    assert_eq!(lu.issue, "repos_infirmerie");
    // Deux corrections, avant / après des soins scellés (jamais en clair), ajout seul.
    let lignes: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT champ, avant, apres FROM ent_infirmerie_passage_correction WHERE passage_id = $1 ORDER BY corrige_le",
    )
    .bind(p.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lignes.len(), 2);
    let soins = lignes.iter().find(|l| l.0 == "soins").unwrap();
    assert!(soins.1.as_deref().is_some_and(|v| v.starts_with("enc:") && !v.contains("S0-")), "avant scellé");
    assert!(soins.2.as_deref().is_some_and(|v| v.starts_with("enc:") && !v.contains("S0-")), "après scellé");
    let issue = lignes.iter().find(|l| l.0 == "issue").unwrap();
    assert_eq!((issue.1.as_deref(), issue.2.as_deref()), (Some("retour_classe"), Some("repos_infirmerie")));
    assert!(sqlx::query("UPDATE ent_infirmerie_passage_correction SET motif = 'effacé' WHERE passage_id = $1")
        .bind(p.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query("DELETE FROM ent_infirmerie_passage_correction WHERE passage_id = $1")
        .bind(p.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // Un passage ouvert ne se corrige pas : il se clôture.
    let ouvert = ent.enregistrer_passage_for_actor(i, ri, passage(&cast, lea, false)).await.unwrap();
    assert!(matches!(
        ent.corriger_passage_for_actor(etab, i, ri, ouvert.id, "issue", "retour_classe", "erreur de saisie").await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

#[tokio::test]
async fn s0_versions_du_pai_figees() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (_, ri) = inf(&cast);
    let v1 = ent.enregistrer_pai_for_actor(ri, pai(&cast, lea), None).await.unwrap();
    ent.enregistrer_pai_for_actor(ri, UpsertPai { mesures_accueil: "S0-mesures-v2".into(), ..pai(&cast, lea) }, None)
        .await
        .unwrap();
    let (courante,): (i32,) = sqlx::query_as("SELECT version FROM ent_pai WHERE id = $1")
        .bind(v1.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let versions: Vec<(i32, String)> = sqlx::query_as(
        "SELECT version, mesures_accueil FROM ent_pai_version_instantane WHERE pai_id = $1 ORDER BY version",
    )
    .bind(v1.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(versions.len() >= 2, "chaque version est figée : {versions:?}");
    assert_eq!(versions.last().unwrap().0, courante);
    assert!(versions.iter().all(|(_, m)| m.starts_with("enc:")), "contenu figé scellé");
    // Les deux dernières versions n'ont pas le même contenu scellé : la première n'est pas écrasée.
    let n = versions.len();
    assert_ne!(versions[n - 1].1, versions[n - 2].1);
    // Ni réécriture d'un instantané, ni réécriture du contenu sans nouvelle version.
    assert!(sqlx::query("UPDATE ent_pai_version_instantane SET motif = 'x' WHERE pai_id = $1")
        .bind(v1.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query("DELETE FROM ent_pai_version_instantane WHERE pai_id = $1")
        .bind(v1.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query("UPDATE ent_pai SET mesures_accueil = 'réécrit' WHERE id = $1")
        .bind(v1.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // Une signature (sans changement de contenu) reste possible.
    let parent = cast.parent_lea.user_id;
    ent.signer_pai_for_actor(etab, parent, "parent", lea, "famille", None).await.unwrap();
}

#[tokio::test]
async fn s0_dispenses_et_dispositifs_masques_hors_cercle_de_soins() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (i, ri) = inf(&cast);
    let jour = today_utc();
    ent.poser_dispense_vs_for_actor(
        ri,
        PoserDispenseVs {
            etablissement_id: etab,
            eleve_id: lea,
            motif: "medical".into(),
            debut: jour,
            fin: jour + Duration::days(10),
            commentaire: S0_DISPENSE.into(),
            actor_user_id: i,
        },
    )
    .await
    .unwrap();
    // L'infirmerie voit le motif médical et le commentaire.
    let vue_inf = ent.list_dispenses_vs_jour_for_actor(etab, i, ri, jour).await.unwrap();
    assert!(vue_inf.iter().any(|d| d.eleve_id == lea && d.commentaire == S0_DISPENSE));
    // Liste du jour (SD-04) et liste par élève : ni commentaire ni motif médical hors infirmerie.
    for (u, r) in non_soignants(&cast) {
        if let Ok(l) = ent.list_dispenses_vs_jour_for_actor(etab, u, r, jour).await {
            for d in &l {
                assert!(d.commentaire.is_empty(), "{r} lit le commentaire d'une dispense du jour");
                assert_ne!(d.motif, domain_eleve::DispenseVsMotif::Medical, "{r} lit le motif médical (jour)");
            }
        }
        if let Ok(l) = ent.list_dispenses_vs_eleve_for_actor(etab, u, r, lea, true).await {
            for d in &l {
                assert!(d.commentaire.is_empty(), "{r} lit le commentaire d'une dispense");
                assert_ne!(d.motif, domain_eleve::DispenseVsMotif::Medical, "{r} lit le motif médical");
            }
        }
    }

    // Dossier de l'élève (SD-21, SD-03) : dispositifs servis à la direction et à l'infirmerie seulement, et jamais
    // module inactif.
    let (d, rd) = (cast.direction.user_id, "direction");
    ent.ouvrir_dispositif_for_actor(
        d,
        rd,
        OuvrirDispositif {
            etablissement_id: etab,
            eleve_id: lea,
            kind: "pps".into(),
            libelle: Some(S0_DISPOSITIF.into()),
            document_id: None,
            date_debut: None,
            date_revision: None,
        },
    )
    .await
    .unwrap();
    let dossier = |u: Uuid, r: &'static str| {
        let ent = &ent;
        async move { ent.get_dossier_for_actor(etab, u, r, lea, jour).await.ok().flatten().map(|d| d.dispositifs) }
    };
    // Socle 35 IN0 (DINC-04) : la nature est servie, jamais le libellé libre.
    let vus = dossier(d, rd).await.unwrap();
    assert!(!vus.is_empty() && vus.iter().all(|x| x.libelle.is_none()), "direction : nature sans libellé libre");
    assert!(!dossier(i, ri).await.unwrap_or_default().is_empty(), "l'infirmerie lit les dispositifs");
    for (u, r) in [
        (cast.admin.user_id, "admin"),
        (cast.administratif.user_id, "administratif"),
        (cast.cpe.user_id, "cpe"),
        (cast.prof.user_id, "prof"),
    ] {
        assert!(dossier(u, r).await.unwrap_or_default().is_empty(), "{r} lit les dispositifs du dossier");
    }
    ent.sante_niveau_labo(etab, false).await.unwrap();
    assert!(dossier(d, rd).await.unwrap_or_default().is_empty(), "module inactif : aucun dispositif");
    assert!(ent.resume_fiche_sante_pdf_for_actor(etab, i, ri, lea).await.is_err(), "module inactif : pas de résumé PDF");
    ent.activer_module_sante_test(etab).await;
}

/// Contre-revue du lot S0 : M1 (avis de santé servi par la brique de notifications), M2 (dispense d'un élève lue d'un
/// responsable sans accès à la santé), M3 (traces de consultation de santé dans les journaux d'audit).
#[tokio::test]
async fn s0_contre_revue_avis_brique_dispenses_et_traces_sante() {
    use crate::tests_notifications_n1::{avis_de, basculer, evenement, publier};
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (i, ri) = inf(&cast);
    let titulaire = cast.parent_lea.user_id;
    let sans = parent_en_plus(&ent, etab, lea, false, false).await;

    // M1 : la brique applique la règle de santé des familles (720) ; le parent sans autorité est exclu, le titulaire
    // est retenu.
    basculer(&ent, etab, crate::ntf::catalogue::PASSAGE_INFIRMERIE.code).await;
    let evt = publier(
        &ent,
        evenement(
            etab,
            "infirmerie.famille_informee",
            ent_events::AggregateKind::Eleve,
            lea,
            serde_json::json!({ "jour": today_utc().to_string() }),
        ),
    )
    .await;
    distribuer(&ent, etab).await;
    let a = avis_de(&ent, etab, evt.id).await;
    assert!(!a.is_empty(), "avis créé par la brique");
    let dest = |compte: Uuid| {
        let ent = &ent;
        let avis = a[0].id;
        async move {
            sqlx::query_as::<_, (bool, Option<String>)>(
                "SELECT retenu, exclusion_code FROM ent_ntf_destinataire
                  WHERE etablissement_id = $1 AND avis_id = $2 AND compte_id = $3",
            )
            .bind(etab)
            .bind(avis)
            .bind(compte)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
        }
    };
    assert_eq!(dest(sans).await, (false, Some("droit_insuffisant".into())), "brique : parent sans autorité");
    assert!(dest(titulaire).await.0, "brique : le titulaire est retenu");

    // M2 : le titulaire lit sa dispense entière ; le parent sans autorité ne lit ni le commentaire ni le motif médical.
    let jour = today_utc();
    ent.poser_dispense_vs_for_actor(
        ri,
        PoserDispenseVs {
            etablissement_id: etab,
            eleve_id: lea,
            motif: "medical".into(),
            debut: jour,
            fin: jour + Duration::days(10),
            commentaire: S0_DISPENSE.into(),
            actor_user_id: i,
        },
    )
    .await
    .unwrap();
    let l = ent.list_dispenses_vs_eleve_for_actor(etab, titulaire, "parent", lea, true).await.unwrap();
    assert!(l.iter().any(|d| d.commentaire == S0_DISPENSE), "le titulaire lit sa dispense");
    let l = ent.list_dispenses_vs_eleve_for_actor(etab, sans, "parent", lea, true).await.unwrap();
    assert!(!l.is_empty(), "la dispense reste listée");
    for d in &l {
        assert!(d.commentaire.is_empty(), "parent sans autorité : commentaire de dispense");
        assert_ne!(d.motif, domain_eleve::DispenseVsMotif::Medical, "parent sans autorité : motif médical");
    }

    // M3 : la consultation du PAI par l'infirmière est tracée, mais la trace ne se lit pas hors du cercle de soins
    // (elle révélerait que l'élève a un PAI) : ni journal de l'élève, ni journal par domaine, ni journal de consultation.
    // Depuis S1, la trace vit dans le journal des accès de la brique santé (`ent_san_acces`).
    ent.enregistrer_pai_for_actor(ri, pai(&cast, lea), None).await.unwrap();
    ent.get_pai_for_actor(etab, i, ri, lea).await.unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND eleve_id = $2 AND categorie = 'pai'",
    )
    .bind(etab)
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(n >= 1, "la consultation est tracée");
    let (d, rd) = (cast.direction.user_id, "direction");
    let j = ent.list_journal_eleve_for_actor(etab, d, rd, lea, 200).await.unwrap();
    assert!(j.iter().all(|e| !(e.domaine == "consultation" && e.action == "pai")), "journal de l'élève : {j:?}");
    let j = ent.list_journal_domaine_for_actor(etab, d, rd, "consultation", 500).await.unwrap();
    assert!(j.iter().all(|e| e.action != "pai" && e.action != "pai_organisation"), "journal par domaine");
    let c = ent.consultations_pour_acteur(rd, etab, d, lea, 500).await.unwrap();
    assert!(c.iter().all(|x| x.action != "pai"), "journal de consultation : {c:?}");
    retirer_parent(&ent, etab, sans).await;
}
