//! Socle 6, lot P8 : préparation de la répartition de N+1 (PRS-50, PRS-52). Aucune migration.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! * aperçu : rien n'est écrit ; décisions par service, titulaire disponible ou non ;
//! * reconduction : services `prevu`, titulaire reconduit s'il a un engagement à la rentrée, sinon vacant ; rejouable ;
//! * comparaison N / N+1 ; ouverture sur confirmation et sur l'année courante seulement ;
//! * droits (`services.gerer`, y compris pour lire) ; cloisonnement par établissement.

use super::*;
use crate::ref_commun::Acteur;
use chrono::{Duration, NaiveDate};
use domain_eleve::DomainError;
use ent_types::personnels_repartition::*;
use ent_types::personnels_services::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-P8-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("p8-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id
}

pub(super) async fn agent_de(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(ent.pool())
    .await
    .expect("agent du compte")
}

pub(super) fn est_interdit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Forbidden)
}
pub(super) fn est_invalide(e: &EntDbError) -> bool {
    matches!(
        e,
        EntDbError::Refus(RefusMetier::Invalide, _)
            | EntDbError::Domain(DomainError::ValeurInvalide)
    )
}
pub(super) fn est_conflit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Refus(RefusMetier::Conflit, _))
}
pub(super) fn est_introuvable(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Domain(DomainError::NotFound))
}

pub(super) struct Cadre {
    pub(super) ent: PgEnt,
    pub(super) etab: Uuid,
    pub(super) jour: NaiveDate,
    pub(super) dir: Uuid,
    pub(super) prof: Uuid,
    /// Titulaire encore en poste à la rentrée.
    pub(super) a: Uuid,
    /// Titulaire dont l'engagement se termine avant la rentrée.
    pub(super) b: Uuid,
    pub(super) annee: Uuid,
    pub(super) suivante: Uuid,
    pub(super) s_a: Uuid,
    pub(super) s_b: Uuid,
    pub(super) s_vacant: Uuid,
}

impl Cadre {
    pub(super) async fn nouveau() -> Option<Cadre> {
        let ent = connecter().await?;
        let etab = Uuid::new_v4();
        let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
        let dir = compte(&ent, etab, "direction").await;
        let prof = compte(&ent, etab, "prof").await;
        let a_user = compte(&ent, etab, "prof").await;
        let b_user = compte(&ent, etab, "prof").await;
        let a = agent_de(&ent, etab, a_user).await;
        let b = agent_de(&ent, etab, b_user).await;
        // B part aujourd'hui : plus d'engagement à la rentrée suivante.
        sqlx::query(
            "UPDATE ent_agent_engagement SET au = $3, motif_fin = 'fin_contrat' WHERE etablissement_id = $1 AND agent_id = $2",
        )
        .bind(etab)
        .bind(b)
        .bind(jour)
        .execute(ent.pool())
        .await
        .unwrap();
        let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
        let sfx = Uuid::new_v4().simple().to_string()[..6].to_string();
        let classe = ent
            .referentiel_creer_classe(
                "administratif",
                etab,
                Some(annee.id),
                &format!("P8{sfx}"),
                Some("4e"),
                Some("4EME"),
            )
            .await
            .unwrap()
            .id;
        let m1 = ent
            .create_matiere(
                CreateMatiere {
                    etablissement_id: etab,
                    code: format!("A{sfx}"),
                    libelle: "Maths".into(),
                    source_nomenclature: None,
                },
                None,
            )
            .await
            .unwrap()
            .id;
        let m2 = ent
            .create_matiere(
                CreateMatiere {
                    etablissement_id: etab,
                    code: format!("B{sfx}"),
                    libelle: "Histoire".into(),
                    source_nomenclature: None,
                },
                None,
            )
            .await
            .unwrap()
            .id;
        let m3 = ent
            .create_matiere(
                CreateMatiere {
                    etablissement_id: etab,
                    code: format!("C{sfx}"),
                    libelle: "Sport".into(),
                    source_nomenclature: None,
                },
                None,
            )
            .await
            .unwrap()
            .id;
        let mut ids = Vec::new();
        for (m, t) in [(m1, Some(a)), (m2, Some(b)), (m3, None)] {
            let s = ent
                .creer_service_for_actor(
                    etab,
                    dir,
                    "direction",
                    &CreerServiceBody {
                        annee_id: Some(annee.id),
                        classe_id: Some(classe),
                        matiere_id: Some(m),
                        heures_hebdo: Some(3.0),
                        titulaire: t.map(|agent_id| TitulaireInitialBody {
                            agent_id,
                            du: Some(annee.date_debut),
                            heures_hebdo: Some(3.0),
                        }),
                        ..Default::default()
                    },
                )
                .await
                .unwrap();
            ids.push(s.id);
        }
        let acteur = Acteur {
            etablissement_id: etab,
            user_id: dir,
            role: "direction",
        };
        let (suivante, _) = ent
            .ref_preparer_annee_suivante(&acteur, annee.id, false)
            .await
            .unwrap();
        Some(Cadre {
            ent,
            etab,
            jour,
            dir,
            prof,
            a,
            b,
            annee: annee.id,
            suivante: suivante.id,
            s_a: ids[0],
            s_b: ids[1],
            s_vacant: ids[2],
        })
    }
    pub(super) fn corps(&self) -> ReconduireRepartitionBody {
        ReconduireRepartitionBody {
            source_annee_id: self.annee,
            cible_annee_id: self.suivante,
            services: None,
            avec_titulaires: true,
        }
    }
    async fn n_services_cible(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM ent_service_enseignement WHERE etablissement_id = $1 AND annee_id = $2")
            .bind(self.etab)
            .bind(self.suivante)
            .fetch_one(self.ent.pool())
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn apercu_sans_ecriture_et_decisions() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P8: ENT_DATABASE_URL");
        return;
    };
    let r = c
        .ent
        .apercu_reconduction_for_actor(c.etab, c.dir, "direction", &c.corps())
        .await
        .unwrap();
    assert!(!r.appliquee);
    assert_eq!(r.reconduits, 3);
    assert_eq!(r.titulaires_reconduits, 1);
    assert_eq!(r.titulaires_indisponibles, 1);
    let ligne = |id: Uuid| r.lignes.iter().find(|l| l.service_id == id).unwrap();
    assert_eq!(ligne(c.s_a).titulaire, "reconductible");
    assert_eq!(ligne(c.s_b).titulaire, "indisponible");
    assert_eq!(ligne(c.s_vacant).titulaire, "aucun");
    assert_eq!(c.n_services_cible().await, 0, "un aperçu n'écrit rien");
    // Sélection : seul un service ; les autres sont laissés de côté.
    let mut b = c.corps();
    b.services = Some(vec![c.s_a]);
    let r = c
        .ent
        .apercu_reconduction_for_actor(c.etab, c.dir, "direction", &b)
        .await
        .unwrap();
    assert_eq!(r.reconduits, 1);
    assert_eq!(
        r.lignes
            .iter()
            .filter(|l| l.decision == "laisse_de_cote")
            .count(),
        2
    );
    // Années incohérentes.
    let mut b = c.corps();
    b.cible_annee_id = c.annee;
    let e = c
        .ent
        .apercu_reconduction_for_actor(c.etab, c.dir, "direction", &b)
        .await
        .unwrap_err();
    assert!(est_invalide(&e));
}

#[tokio::test]
async fn reconduction_titulaires_vacants_rejouable_et_comparaison() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P8: ENT_DATABASE_URL");
        return;
    };
    let r = c
        .ent
        .reconduire_repartition_for_actor(c.etab, c.dir, "direction", &c.corps())
        .await
        .unwrap();
    assert!(r.appliquee);
    assert_eq!(r.reconduits, 3);
    assert_eq!(c.n_services_cible().await, 3);
    let nouveau_a = r
        .lignes
        .iter()
        .find(|l| l.service_id == c.s_a)
        .unwrap()
        .nouveau_service_id
        .unwrap();
    let (etat, source): (String, String) = sqlx::query_as(
        "SELECT etat, source FROM ent_service_enseignement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(nouveau_a)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!((etat.as_str(), source.as_str()), ("prevu", "reconduction"));
    let (origine, agent): (String, Uuid) = sqlx::query_as(
        "SELECT origine, agent_id FROM ent_service_intervenant WHERE etablissement_id = $1 AND service_id = $2",
    )
    .bind(c.etab)
    .bind(nouveau_a)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!((origine.as_str(), agent), ("reconduction", c.a));
    // Le titulaire parti n'est pas reconduit : service vacant, aucune intervention.
    let nouveau_b = r
        .lignes
        .iter()
        .find(|l| l.service_id == c.s_b)
        .unwrap()
        .nouveau_service_id
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_service_intervenant WHERE etablissement_id = $1 AND service_id = $2")
        .bind(c.etab)
        .bind(nouveau_b)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(n, 0);
    // Rejouable : rien n'est dupliqué.
    let r2 = c
        .ent
        .reconduire_repartition_for_actor(c.etab, c.dir, "direction", &c.corps())
        .await
        .unwrap();
    assert_eq!((r2.reconduits, r2.deja_presents), (0, 3));
    assert_eq!(c.n_services_cible().await, 3);
    // Comparaison N / N+1.
    let k = c
        .ent
        .comparaison_repartition_for_actor(c.etab, c.dir, "direction", c.annee, c.suivante)
        .await
        .unwrap();
    assert_eq!(
        (k.services_source, k.services_cible, k.vacants_cible),
        (3, 3, 2)
    );
    assert_eq!((k.non_reconduits, k.nouveaux), (0, 0));
    let la = k.agents.iter().find(|l| l.agent_id == c.a).unwrap();
    assert_eq!((la.services_source, la.services_cible), (1, 1));
    assert!((la.heures_cible - 3.0).abs() < 1e-9);
    let lb = k.agents.iter().find(|l| l.agent_id == c.b).unwrap();
    assert_eq!((lb.services_source, lb.services_cible), (1, 0));
    // Un titulaire fusionné ou parti ne laisse aucun droit : le service prévu n'ouvre rien.
    let visibles: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_service_enseignement WHERE etablissement_id = $1 AND annee_id = $2 AND etat <> 'prevu'")
        .bind(c.etab)
        .bind(c.suivante)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(visibles, 0);
}

#[tokio::test]
async fn droits_cloisonnement_et_ouverture() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P8: ENT_DATABASE_URL");
        return;
    };
    let e = c
        .ent
        .reconduire_repartition_for_actor(c.etab, c.prof, "prof", &c.corps())
        .await
        .unwrap_err();
    assert!(est_interdit(&e));
    let e = c
        .ent
        .apercu_reconduction_for_actor(c.etab, c.prof, "prof", &c.corps())
        .await
        .unwrap_err();
    assert!(est_interdit(&e));
    let autre = Uuid::new_v4();
    let dir2 = compte(&c.ent, autre, "direction").await;
    let e = c
        .ent
        .apercu_reconduction_for_actor(autre, dir2, "direction", &c.corps())
        .await
        .unwrap_err();
    assert!(est_introuvable(&e));
    // Ouverture : confirmation obligatoire, année courante seulement.
    c.ent
        .reconduire_repartition_for_actor(c.etab, c.dir, "direction", &c.corps())
        .await
        .unwrap();
    let mut o = OuvrirRepartitionBody {
        annee_id: c.suivante,
        services: None,
        confirmer: false,
    };
    let e = c
        .ent
        .ouvrir_repartition_for_actor(c.etab, c.dir, "direction", &o)
        .await
        .unwrap_err();
    assert!(est_invalide(&e));
    o.confirmer = true;
    let e = c
        .ent
        .ouvrir_repartition_for_actor(c.etab, c.dir, "direction", &o)
        .await
        .unwrap_err();
    assert!(est_conflit(&e), "l'année en préparation ne s'ouvre pas");
    // Sur l'année courante : un service prévu s'ouvre, un identifiant inconnu est ignoré.
    let prevu = c
        .ent
        .creer_service_for_actor(
            c.etab,
            c.dir,
            "direction",
            &CreerServiceBody {
                annee_id: Some(c.annee),
                matiere_libelle: Some("Latin".into()),
                classe_id: Some(
                    sqlx::query_scalar(
                        "SELECT classe_id FROM ent_service_enseignement WHERE id = $1",
                    )
                    .bind(c.s_a)
                    .fetch_one(c.ent.pool())
                    .await
                    .unwrap(),
                ),
                etat: Some("prevu".into()),
                du: Some(c.jour + Duration::days(0)),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let o = OuvrirRepartitionBody {
        annee_id: c.annee,
        services: Some(vec![prevu.id, Uuid::new_v4()]),
        confirmer: true,
    };
    let r = c
        .ent
        .ouvrir_repartition_for_actor(c.etab, c.dir, "direction", &o)
        .await
        .unwrap();
    assert_eq!((r.ouverts, r.vacants, r.ignores), (1, 1, 1));
    let etat: String =
        sqlx::query_scalar("SELECT etat FROM ent_service_enseignement WHERE id = $1")
            .bind(prevu.id)
            .fetch_one(c.ent.pool())
            .await
            .unwrap();
    assert_eq!(etat, "ouvert");
}
