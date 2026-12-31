//! Évaluations (socle 2, S2-7) contre le **vrai** backend (`ent_api::app`) et une base
//! PostgreSQL **locale** de test : rendu serveur des écrans, puis une période complète avec le
//! client typé du frontend (grille V3 → publication → relevé famille → fermeture → bulletin
//! publié → PDF → export LSU) et les refus attendus. Depuis V3b, la saisie, la publication et la
//! lecture passent par le MÊME modèle `eva_*` : l'ancienne grille (écriture dans `ent_devoir` /
//! `ent_note`) est fermée (410).
//!
//! Lancement (voir `contre_backend.rs`) :
//!   cd ent-rust/web && cargo test -p ent-web-server --features labo --test evaluations -- --test-threads=1 --nocapture
//!
//! Sans `ENT_DATABASE_URL`, les tests sont ignorés (message « SKIP »).
#![cfg(feature = "labo")]

use std::net::SocketAddr;

use chrono::Duration;
use ent_types::evaluations::{
    CreerConseilBody, DecisionConseilBody, GenererBulletinsBody, PublierBulletinsBody,
    TenirConseilBody,
};
use ent_types::evaluations_v3::{
    CelluleSaisieDto, CreerEvaluationV3Body, PublierV3Body, SaisieLotBody,
};
use ent_web_api::{ApiClient, ApiError};
use ent_web_server::labo::{self, Labo};
use uuid::Uuid;

async fn demarrer() -> Option<String> {
    let Ok(url) = std::env::var("ENT_DATABASE_URL") else {
        eprintln!("SKIP : ENT_DATABASE_URL absent (sourcer scripts/env.sh)");
        return None;
    };
    let parsed = ent_db::assert_local_postgres_url(&url)
        .unwrap_or_else(|e| panic!("base de test locale uniquement : {e}"));
    let nom_base = parsed.path().trim_start_matches('/').to_ascii_lowercase();
    assert!(
        ["test", "proto", "lab"]
            .iter()
            .any(|m| nom_base.contains(m)),
        "le nom de la base doit contenir test, proto ou lab (refusé : {nom_base})"
    );
    let (app, _) = ent_web_server::routeur_complet()
        .await
        .expect("démarrage ent-api + web");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    Some(format!("http://{addr}"))
}

async fn client_de(base: &str, l: &Labo, email: &str) -> ApiClient {
    let s = labo::connecter(base, l, email)
        .await
        .unwrap_or_else(|e| panic!("connexion {email} : {e:?}"));
    ApiClient::new(base, Some(s.token))
}

fn personnel<'a>(l: &'a Labo, role: &str) -> &'a labo::Personnel {
    l.personnel
        .iter()
        .find(|p| p.role == role)
        .unwrap_or_else(|| panic!("personnel {role} de labo"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pages_evaluations_rendues_par_le_serveur() {
    let Some(base) = demarrer().await else { return };
    let id = Uuid::nil();
    for chemin in [
        "/web/evaluations".to_string(),
        format!("/web/evaluations/grille?service={id}&periode={id}"),
        format!("/web/evaluations/classes/{id}?periode={id}"),
        format!("/web/evaluations/conseils/{id}"),
        format!("/web/evaluations/bulletins?classe={id}&periode={id}"),
        format!("/web/evaluations/eleves/{id}"),
    ] {
        let r = reqwest::get(format!("{base}{chemin}")).await.unwrap();
        assert_eq!(r.status(), 200, "{chemin}");
        assert!(
            r.headers().contains_key("content-security-policy"),
            "CSP {chemin}"
        );
        let html = r.text().await.unwrap();
        assert!(
            !html.contains(" style=\""),
            "aucun style en ligne (CSP) : {chemin}"
        );
        assert!(html.contains("lang=\"fr\""), "{chemin}");
    }
}

/// Une période complète, avec le client du frontend, et les permissions.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn periode_complete_avec_le_client_du_frontend() {
    let Some(base) = demarrer().await else { return };
    let l = labo::bootstrap(&base).await.expect("labo");
    let etab = l.etablissement_id;
    let url = std::env::var("ENT_DATABASE_URL").unwrap();
    let ent = ent_db::PgEnt::connect(&url).await.expect("connexion base");
    ent.migrate().await.expect("migrations");

    // Préparation du référentiel (hors périmètre de l'écran) : classe, matière, service du
    // professeur (PP), un élève neuf et le responsable de Harry lié avec « voir les notes ».
    let prof = personnel(&l, "prof");
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let suffixe = &Uuid::new_v4().simple().to_string()[..6];
    let classe = ent
        .referentiel_creer_classe(
            "admin",
            etab,
            Some(annee.id),
            &format!("W27-{suffixe}"),
            None,
            None,
        )
        .await
        .unwrap();
    let matiere = ent
        .create_matiere(
            ent_db::CreateMatiere {
                etablissement_id: etab,
                code: format!("WM{suffixe}"),
                libelle: "Mathématiques".into(),
                source_nomenclature: None,
            },
            None,
        )
        .await
        .unwrap();
    let service = ent
        .referentiel_creer_service(
            "admin",
            etab,
            ent_db::CreerService {
                prof_user_id: prof.user_id,
                matiere_id: Some(matiere.id),
                classe_id: Some(classe.id),
                groupe_id: None,
                professeur_principal: true,
            },
        )
        .await
        .unwrap();
    let eleve = ent
        .create_eleve(ent_db::CreateEleve {
            etablissement_id: etab,
            nom: "Lovegood".into(),
            prenom: "Luna".into(),
            ine: Some("123456789ZZ".into()),
            sexe: None,
            date_naissance: None,
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: None,
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap();
    // Affectation dès la rentrée de l'année : la date par défaut est « aujourd'hui » (règle 33, jamais l'horloge réelle), et
    // l'élève n'était alors pas dans la classe à la date des évaluations du test (rentrée + 30 jours).
    ent.referentiel_affecter_eleve_classe(
        "admin",
        etab,
        classe.id,
        eleve.id,
        Some(annee.date_debut),
    )
    .await
    .unwrap();
    let parent = l
        .personas
        .iter()
        .find(|p| p.role == "parent" && p.label.contains("Harry"))
        .expect("parent de Harry");
    let c_parent = client_de(&base, &l, &parent.email).await;
    let parent_id = c_parent.moi().await.expect("moi").user_id;
    ent.link_parent(ent_db::CreateLien {
        etablissement_id: etab,
        eleve_id: eleve.id,
        user_id: parent_id,
        foyer_id: None,
        lien: "responsable".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: false,
        peut_autoriser_sorties: false,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    // V3e (item 5) : le test ne dépend plus du jour réel. La date de référence est un jour de l'année scolaire courante (30
    // jours après sa rentrée), jamais « aujourd'hui » : ni le chevauchement de périodes, ni la date de fin de trimestre, ni
    // le jour où la CI tourne ne changent l'issue.
    let t = annee.date_debut + Duration::days(30);
    let periode = ent
        .creer_note_periode(ent_db::CreerNotePeriode {
            etablissement_id: etab,
            code: format!("W{suffixe}"),
            libelle: "Trimestre W".into(),
            date_debut: (t - Duration::days(5)).max(annee.date_debut),
            date_fin: (t + Duration::days(20)).min(annee.date_fin),
            actor_user_id: None,
        })
        .await
        .unwrap();

    // 1. Le professeur voit son enseignement, crée deux évaluations et saisit la grille V3.
    let c_prof = client_de(&base, &l, &prof.email).await;
    let services = c_prof.services_evaluables().await.expect("services");
    assert!(services.iter().any(|s| s.service_id == service.id));
    let periodes = c_prof.periodes_notes().await.expect("périodes");
    assert!(periodes
        .iter()
        .any(|p| p.id == periode.id && p.statut == "ouverte"));
    let enseignements = c_prof.eva3_enseignements().await.expect("enseignements");
    let cours = enseignements
        .iter()
        .find(|e| e.matiere_id == Some(matiere.id))
        .expect("le cours de la classe")
        .cours_id;
    let periodes_cours = c_prof
        .eva3_periodes(cours)
        .await
        .expect("périodes du cours");
    // « La période du jour » : l'historique peut porter PLUSIEURS périodes qui couvrent ce jour (la projection de la période
    // de notes `W…` créée plus haut recouvre le trimestre du labo). La base départage par la plus précise (la plus courte),
    // puis la plus ancienne (migration 476 : cause du rouge intermittent de la CI 463 d'ENT, où elle rendait l'une ou
    // l'autre selon le plan d'exécution) : le test choisit de la même façon, au lieu de prendre « la première trouvée ».
    let mut du_jour: Vec<_> = periodes_cours
        .iter()
        .filter(|p| p.date_debut <= t && t <= p.date_fin)
        .collect();
    du_jour.sort_by_key(|p| (p.date_fin - p.date_debut, p.date_debut, p.date_fin, p.id));
    let periode_eva = (*du_jour.first().expect("la période du jour")).clone();
    let mut evaluations = Vec::new();
    for (titre, coef_m, bareme_m) in [("Contrôle", 1_000, 20_000), ("Exposé", 2_000, 10_000)] {
        evaluations.push(
            c_prof
                .eva3_creer(&CreerEvaluationV3Body {
                    cours_id: cours,
                    titre: titre.into(),
                    date_eval: t,
                    bareme_m,
                    coef_m,
                    comptage: None,
                    hors_bareme_autorise: false,
                    sous_matiere_id: None,
                    restreinte_a: vec![],
                    publication: None,
                    publication_prevue_le: None,
                    annoncee: false,
                })
                .await
                .expect("évaluation"),
        );
    }
    // La grille de l'écran : le texte tapé part, le serveur l'analyse (14,5 ; « abs »).
    for (e, texte) in evaluations.iter().zip(["14,5", "abs"]) {
        let r = c_prof
            .eva3_saisir(&SaisieLotBody {
                cours_id: cours,
                cellules: vec![CelluleSaisieDto {
                    evaluation_id: e.id,
                    eleve_id: eleve.id,
                    texte: texte.into(),
                    version_attendue: None,
                    motif: None,
                }],
                origine: None,
            })
            .await
            .expect("saisie");
        assert_eq!(r.cellules[0].issue, "ecrit", "{r:?}");
    }
    let g = c_prof
        .eva3_grille(cours, periode_eva.id)
        .await
        .expect("grille");
    let ligne = g.eleves.iter().find(|x| x.eleve_id == eleve.id).unwrap();
    assert_eq!(ligne.moyenne_m, Some(14_500), "l'absent ne compte pas");
    assert!(g.peut_saisir);

    // 2. Avant publication, la famille ne voit rien ; après, le relevé montre l'évaluation.
    let r = c_parent
        .releve_eleve(eleve.id, periode.id)
        .await
        .expect("relevé");
    assert!(r.matieres.iter().all(|m| m.evaluations.is_empty()));
    c_prof
        .eva3_publication(
            evaluations[0].id,
            &PublierV3Body {
                action: "maintenant".into(),
                prevue_le: None,
                prevue_locale: None,
                motif: None,
            },
        )
        .await
        .expect("publication");
    let r = c_parent
        .releve_eleve(eleve.id, periode.id)
        .await
        .expect("relevé");
    let m = r
        .matieres
        .iter()
        .find(|m| m.matiere_id == matiere.id)
        .unwrap();
    assert_eq!((m.evaluations.len(), m.moyenne), (1, Some(14.5)));
    // La famille ne saisit pas, ne lit pas la grille ; l'ancienne grille est fermée (410).
    assert!(matches!(
        c_parent.eva3_grille(cours, periode_eva.id).await,
        Err(ApiError::Interdit(_))
    ));
    assert!(c_prof.grille_notes(service.id, periode.id).await.is_err());

    // 3. Direction : fermeture, génération, publication ; la famille télécharge le PDF.
    let c_dir = client_de(&base, &l, &personnel(&l, "direction").email).await;
    assert!(matches!(
        c_prof
            .changer_statut_periode(periode.id, "fermee", None)
            .await,
        Err(ApiError::Interdit(_))
    ));
    // Conseil : planifié et décidé par la direction, tenu par le professeur principal, refusé au CPE.
    let conseil = c_dir
        .creer_conseil(&CreerConseilBody {
            classe_id: classe.id,
            periode_id: periode.id,
            jour: t,
            heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            lieu: String::new(),
        })
        .await
        .expect("conseil");
    c_dir
        .decider_conseil(
            conseil.id,
            &DecisionConseilBody {
                eleve_id: eleve.id,
                appreciation: "Très bon trimestre.".into(),
                mention: Some("felicitations".into()),
                decision_code: None,
                avis_orientation: None,
            },
        )
        .await
        .expect("décision");
    let prep = c_prof
        .preparation_conseil(conseil.id)
        .await
        .expect("préparation");
    assert!(prep.peut_decider && prep.decisions_le.is_some());
    let lu = TenirConseilBody {
        decisions_le: prep.decisions_le,
    };
    let c_cpe = client_de(&base, &l, &personnel(&l, "cpe").email).await;
    assert!(matches!(
        c_cpe.tenir_conseil(conseil.id, &lu).await,
        Err(ApiError::Interdit(_))
    ));
    for _ in 0..2 {
        let c = c_prof.tenir_conseil(conseil.id, &lu).await.expect("tenir");
        assert_eq!(c.statut, "tenu");
    }
    let p = c_dir
        .changer_statut_periode(periode.id, "fermee", None)
        .await
        .expect("fermeture");
    assert_eq!(p.statut, "fermee");
    let gen = c_dir
        .generer_bulletins(&GenererBulletinsBody {
            classe_id: classe.id,
            periode_id: periode.id,
            motif: None,
            sans_conseil: false,
        })
        .await
        .expect("génération");
    assert_eq!(gen.bulletins.len(), 1);
    assert!(!gen.conseil_non_tenu);
    assert!(c_parent.bulletins_eleve(eleve.id).await.unwrap().is_empty());
    c_dir
        .publier_bulletins(&PublierBulletinsBody {
            classe_id: classe.id,
            periode_id: periode.id,
        })
        .await
        .expect("publication");
    let b = c_parent.bulletins_eleve(eleve.id).await.expect("bulletins");
    assert_eq!(b.len(), 1);
    let pdf = c_parent.bulletin_pdf(b[0].id).await.expect("PDF");
    assert!(pdf.starts_with(b"%PDF-1.4"));
    let detail = c_parent.bulletin(b[0].id).await.expect("détail");
    assert_eq!(detail.contenu.moyenne_generale, Some(14.5));
    let mention = detail.contenu.conseil.and_then(|c| c.mention);
    assert_eq!(mention.as_deref(), Some("felicitations"));

    // 4. Export LSU par le secrétariat, avec l'avertissement [NV].
    let c_adm = client_de(&base, &l, &personnel(&l, "administratif").email).await;
    let e = c_adm
        .exporter_livret("lsu", classe.id, periode.id)
        .await
        .expect("export");
    assert!(e.avertissement.contains("[NV]"));
    assert!(e.contenu.contains("id-be=\"123456789ZZ\""));
    assert!(matches!(
        c_prof.exporter_livret("lsu", classe.id, periode.id).await,
        Err(ApiError::Interdit(_))
    ));
}
