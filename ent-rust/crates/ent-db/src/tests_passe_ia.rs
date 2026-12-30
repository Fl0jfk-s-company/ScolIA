//! Passe de sécurité du 2026-12-25 (assistant IA, bulletins, parcours, suivi). Contre PostgreSQL (feature `labo`).

use crate::brouillons::{NouveauBrouillon, NouvelElement, OrigineBrouillon};
use crate::eleve_confidentialite::PoserConfidentialite;
use crate::ia_journal::{DecisionJournal, EntreeJournal};
use crate::ia_repo::IaReglageModif;
use crate::ref_commun::Acteur;
use crate::service::EntDbError;
use crate::tests_evaluations::{devoir, monde, r, statut, GrilleHistorique};
use crate::tests_paie_rh1::donner;
use crate::tests_sante_s3::labo;
use crate::tests_suivi_so1::agent;
use chrono::{Duration, Utc};
use ent_types::bulletin_reglages::*;
use ent_types::evaluations::*;
use uuid::Uuid;

/// La nature d'un dispositif au bulletin n'est lue, parmi le personnel, que par la direction et l'infirmerie.
#[tokio::test]
async fn les_accompagnements_du_bulletin_sont_retires_au_professeur() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let eleve = m.eleves[0];
    let d = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Contrôle", 1.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d.id,
        &SaisieGrilleBody {
            resultats: vec![r(eleve, "note", Some(14.0))],
        },
    )
    .await
    .unwrap();
    ent.publier_devoir_for_actor(etab, prof, "prof", d.id)
        .await
        .unwrap();
    statut(&ent, &cast, &m, "fermee").await;
    sqlx::query(
        "INSERT INTO ent_eleve_dispositif (id, etablissement_id, eleve_id, kind, date_debut)
         SELECT gen_random_uuid(), $1, $2, 'pap', date_debut FROM ent_note_periode WHERE id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(m.periode)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let ecran = ent
        .ecran_reglages_bulletin_for_actor(etab, dir, "direction", "college")
        .await
        .unwrap();
    let mut reglage = ReglageBulletinDto::defaut("college");
    reglage.accompagnements = true;
    let corps = EnregistrerReglagesBulletinBody {
        reglage,
        matieres: ecran.matieres.clone(),
    };
    ent.enregistrer_reglages_bulletin_for_actor(etab, dir, "direction", &corps)
        .await
        .unwrap();
    let gen = GenererBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
        motif: None,
        sans_conseil: false,
    };
    let rapport = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen)
        .await
        .unwrap();
    let id = rapport
        .bulletins
        .iter()
        .find(|x| x.eleve_id == eleve)
        .unwrap()
        .id;

    let vu_dir = ent
        .bulletin_detail_for_actor(etab, dir, "direction", id)
        .await
        .unwrap()
        .contenu;
    assert!(!vu_dir.rubriques.accompagnements.is_empty());
    let vu_prof = ent
        .bulletin_detail_for_actor(etab, prof, "prof", id)
        .await
        .unwrap()
        .contenu;
    assert!(vu_prof.rubriques.accompagnements.is_empty());
    let (_, pdf_dir) = ent
        .bulletin_pdf_for_actor(etab, dir, "direction", id)
        .await
        .unwrap();
    let (_, pdf_prof) = ent
        .bulletin_pdf_for_actor(etab, prof, "prof", id)
        .await
        .unwrap();
    assert!(
        pdf_dir != pdf_prof,
        "le PDF du professeur est recomposé sans la rubrique"
    );

    // Le bulletin publié se range au dossier de l'élève : la règle est la même par cette porte.
    ent.publier_bulletins_for_actor(
        etab,
        dir,
        "direction",
        &PublierBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
        },
    )
    .await
    .unwrap();
    let doc: Uuid = sqlx::query_scalar("SELECT document_id FROM ent_bulletin WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .bulletin_du_document_sans_accompagnements(etab, "direction", doc)
        .await
        .unwrap()
        .is_none());
    assert!(ent
        .bulletin_du_document_sans_accompagnements(etab, "parent", doc)
        .await
        .unwrap()
        .is_none());
    let recompose = ent
        .bulletin_du_document_sans_accompagnements(etab, "administratif", doc)
        .await
        .unwrap();
    assert!(recompose.is_some_and(|p| p != pdf_dir));
}

/// Un élève protégé ne se lit ni ne s'inscrit par les certificats de parcours d'un tiers.
#[tokio::test]
async fn un_eleve_protege_est_retire_des_parcours_d_un_tiers() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea) = (c.etablissement_id, c.eleve_lea_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cpe = Acteur {
        etablissement_id: etab,
        user_id: c.cpe.user_id,
        role: "cpe",
    };
    let p = ent.parcours_creer(&cpe, "Secourisme", "").await.unwrap();
    ent.parcours_inscrire(&cpe, p, None, &[lea]).await.unwrap();
    assert_eq!(
        ent.parcours_attributions(&cpe, Some(p))
            .await
            .unwrap()
            .len(),
        1
    );
    ent.poser_confidentialite_a(
        "direction",
        PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: lea,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: Some(jour),
            au: None,
            acteur: c.direction.user_id,
        },
        Utc::now(),
    )
    .await
    .unwrap();
    assert!(ent
        .parcours_attributions(&cpe, Some(p))
        .await
        .unwrap()
        .is_empty());
    let autre = ent.parcours_creer(&cpe, "Code", "").await.unwrap();
    assert!(ent
        .parcours_inscrire(&cpe, autre, None, &[lea])
        .await
        .is_err());
}

/// Un membre de la cellule parti (accès échu) n'est plus compté comme lecteur.
#[tokio::test]
async fn un_agent_parti_n_est_plus_un_lecteur_de_preoccupation() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, dir, prof) = (c.etablissement_id, c.direction.user_id, c.prof.user_id);
    donner(
        &ent,
        etab,
        dir,
        &[
            "suivi.cellule_protection.gerer",
            "suivi.preoccupation.traiter",
        ],
    )
    .await;
    donner(&ent, etab, prof, &["suivi.preoccupation.signaler"]).await;
    let a = agent(&ent, etab, dir).await;
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", a, "titulaire")
        .await
        .unwrap();
    let signaler = || {
        ent.preoccupation_signaler_avec_accuse(
            etab,
            prof,
            "prof",
            c.eleve_lea_id,
            "direct",
            None,
            "protection",
            None,
            false,
            "Elle pleure souvent.",
        )
    };
    assert!(signaler().await.unwrap().1);
    sqlx::query("UPDATE ent_membership SET date_fin = DATE '2000-01-01' WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(!signaler().await.unwrap().1);
}

/// Le nom de naissance et les autres prénoms sont masqués avant tout envoi à un modèle.
#[tokio::test]
async fn les_noms_a_masquer_couvrent_naissance_et_autres_prenoms() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let eleve = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, date_naissance)
         VALUES ($1, $2, 'Usage', 'Alix', 'actif', '3C', '2012-05-02')",
    )
    .bind(eleve)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // L'identité ne s'écrit que par sa projection : même voie que les commandes d'état civil.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET nom_naissance = 'Naissance', prenoms = ARRAY['Alix', 'Capucine'] WHERE id = $1")
        .bind(eleve)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (personnes, _) = ent.ia_noms_a_masquer(etab).await.unwrap();
    for nom in ["Alix Usage", "Alix Naissance", "Capucine Usage"] {
        assert!(personnes.iter().any(|p| p.nom == nom), "{nom}");
    }
}

/// Deux demandes simultanées ne dépassent pas le quota ; une réservation non partie est rendue.
#[tokio::test]
async fn le_quota_se_reserve_avant_l_envoi() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, adm, prof) = (c.etablissement_id, c.admin.user_id, c.prof.user_id);
    donner(&ent, etab, adm, &["ia.parametrer"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            quota_personnel_jour: Some(1),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let reserver =
        || ent.ia_envoi_reserver(etab, prof, ent_ia::Profil::Personnel, "assistant.question");
    let (a, b) = tokio::join!(reserver(), reserver());
    let (a, b) = (a.unwrap(), b.unwrap());
    assert!(a.is_some() != b.is_some(), "une seule place");
    let jour = a.or(b).unwrap();
    // Rien n'est parti : la place est rendue.
    let e = EntreeJournal::simple(
        prof,
        ent_ia::Profil::Personnel,
        "assistant.question",
        DecisionJournal::RefuseSensibilite,
    );
    ent.ia_tracer_envoi_reserve(etab, &e, jour).await.unwrap();
    assert!(reserver().await.unwrap().is_some());
}

/// Le contenu d'un brouillon jamais confirmé ne survit pas à son délai.
#[tokio::test]
async fn un_brouillon_echu_perd_son_contenu() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, auteur) = (c.etablissement_id, c.prof.user_id);
    let id = ent
        .brouillon_creer(
            etab,
            NouveauBrouillon {
                origine: OrigineBrouillon::Assistant,
                commande_code: "absence.justifier".into(),
                auteur_user_id: Some(auteur),
                destinataire: None,
                regle_execution_id: None,
                conversation_id: None,
                niveau: "N1".into(),
                apercu_texte: "Justifier l'absence de Léa".into(),
                commentaire_ia: Some("Message de la famille".into()),
                parametres: vec![],
                elements: vec![NouvelElement {
                    objet_type: "absence".into(),
                    objet_id: Uuid::new_v4(),
                    apercu_ligne: "Lundi, 8 h".into(),
                }],
                etat_simule: "etat-A".into(),
                validite_minutes: Some(1),
                session_creation_id: None,
            },
        )
        .await
        .unwrap();
    assert!(
        ent.brouillon_purger(etab, Utc::now() + Duration::minutes(2))
            .await
            .unwrap()
            >= 1
    );
    let vue = ent
        .brouillon_lire_pour_acteur(etab, auteur, id)
        .await
        .unwrap()
        .expect("l'état reste lisible");
    assert!(vue.apercu_texte.is_empty() && vue.commentaire_ia.is_none() && vue.elements.is_empty());
}

/// L'auteur de la conversation visée ne clôt pas l'incident (il lèverait le gel).
#[tokio::test]
async fn l_auteur_vise_ne_clot_pas_l_incident() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, adm, prof) = (c.etablissement_id, c.admin.user_id, c.prof.user_id);
    donner(
        &ent,
        etab,
        adm,
        &["ia.parametrer", "ia.utiliser", "ia.journal.lire"],
    )
    .await;
    donner(&ent, etab, prof, &["ia.utiliser", "ia.journal.lire"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            formation_obligatoire: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let conv = ent
        .ia_conversation_creer(etab, prof, "prof", None, "Titre")
        .await
        .unwrap();
    let inc = ent
        .ia_incident_ouvrir(etab, adm, "admin", conv, "autre")
        .await
        .unwrap();
    let r = ent.ia_incident_clore(etab, prof, "prof", inc).await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    ent.ia_incident_clore(etab, adm, "admin", inc)
        .await
        .unwrap();
}
