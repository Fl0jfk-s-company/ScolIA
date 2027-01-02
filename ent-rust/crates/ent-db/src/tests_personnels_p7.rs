//! Socle 6, lot P7 : départ guidé d'un agent (PRS-30/31/32). Migration 6433.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! * planification : motif codé, un seul départ planifié par agent, engagement déterminé ;
//! * récapitulatif calculé ; exécution : tout se termine à la date, engagement clos, accès fermé ;
//! * annulation ; refus des éléments qui commencent après la date ; décès : aucun motif dans l'événement ;
//! * droit `PersonnelsGerer` seul ; cloisonnement par établissement ; gardes SQL.

use super::*;
use chrono::{Duration, NaiveDate};
use domain_eleve::DomainError;
use ent_types::personnels_depart::*;
use ent_types::personnels_missions::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-P7-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("p7-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id
}

async fn agent_de(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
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

/// Remplace les engagements de l'agent par un seul engagement `titulaire` ouvert depuis `du`.
async fn engagement(ent: &PgEnt, etab: Uuid, agent: Uuid, du: NaiveDate) -> Uuid {
    sqlx::query("DELETE FROM ent_agent_engagement WHERE etablissement_id = $1 AND agent_id = $2")
        .bind(etab)
        .bind(agent)
        .execute(ent.pool())
        .await
        .expect("retrait des engagements");
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, nature, employeur_type)
         VALUES ($1, $2, $3, $4, 'titulaire', 'etat')",
    )
    .bind(id)
    .bind(etab)
    .bind(agent)
    .bind(du)
    .execute(ent.pool())
    .await
    .expect("engagement");
    id
}

fn est_conflit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Refus(RefusMetier::Conflit, _))
}
fn est_invalide(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Refus(RefusMetier::Invalide, _) | EntDbError::Domain(DomainError::ValeurInvalide))
}
fn est_introuvable(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Domain(DomainError::NotFound))
}
fn est_interdit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Forbidden)
}

struct Cadre {
    ent: PgEnt,
    etab: Uuid,
    jour: NaiveDate,
    direction: Uuid,
    prof: Uuid,
    user: Uuid,
    agent: Uuid,
}

impl Cadre {
    async fn nouveau() -> Option<Cadre> {
        let ent = connecter().await?;
        let etab = Uuid::new_v4();
        let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
        let direction = compte(&ent, etab, "direction").await;
        let prof = compte(&ent, etab, "prof").await;
        let user = compte(&ent, etab, "prof").await;
        let agent = agent_de(&ent, etab, user).await;
        engagement(&ent, etab, agent, jour - Duration::days(200)).await;
        Some(Cadre { ent, etab, jour, direction, prof, user, agent })
    }
    fn j(&self, n: i64) -> NaiveDate {
        self.jour + Duration::days(n)
    }
    fn corps(&self, n: i64, motif: &str) -> PlanifierDepartBody {
        PlanifierDepartBody { engagement_id: None, date_depart: self.j(n), motif_fin: motif.to_string() }
    }
    async fn planifier(&self, n: i64, motif: &str) -> Result<DepartDto, EntDbError> {
        self.ent
            .planifier_depart_for_actor(self.etab, self.direction, "direction", self.agent, &self.corps(n, motif))
            .await
    }
    async fn mission(&self, du: i64, au: i64) -> Uuid {
        let annee = self.ent.referentiel_annee_courante_assuree(self.etab).await.unwrap();
        let sfx = Uuid::new_v4().simple().to_string()[..6].to_string();
        let classe = self
            .ent
            .referentiel_creer_classe("administratif", self.etab, Some(annee.id), &format!("D{sfx}"), Some("4e"), Some("4EME"))
            .await
            .unwrap()
            .id;
        self.ent
            .nommer_mission_for_actor(
                self.etab,
                self.direction,
                "direction",
                &NommerMissionBody {
                    type_code: Some("professeur_principal".into()),
                    agent_id: self.agent,
                    perimetres: vec![PerimetreMissionDto { nature: "classe".into(), cible_id: Some(classe), discipline_code: None }],
                    annee_id: Some(annee.id),
                    du: Some(self.j(du)),
                    au: Some(self.j(au)),
                    ..Default::default()
                },
            )
            .await
            .unwrap()
            .id
    }
}

#[tokio::test]
async fn planification_motif_unicite_et_droit() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P7: ENT_DATABASE_URL");
        return;
    };
    assert!(est_invalide(&c.planifier(5, "inconnu").await.unwrap_err()));
    assert!(est_invalide(&c.planifier(-4000, "mutation").await.unwrap_err()));
    let e = c
        .ent
        .planifier_depart_for_actor(c.etab, c.prof, "prof", c.agent, &c.corps(5, "mutation"))
        .await
        .unwrap_err();
    assert!(est_interdit(&e));
    let d = c.planifier(5, "mutation").await.unwrap();
    assert_eq!(d.statut, "planifie");
    assert_eq!(d.date_depart, c.j(5));
    assert!(est_conflit(&c.planifier(6, "mutation").await.unwrap_err()));
    let liste = c.ent.departs_agent_for_actor(c.etab, c.direction, "direction", c.agent).await.unwrap();
    assert_eq!(liste.len(), 1);
    // Autre établissement : introuvable.
    let autre = Uuid::new_v4();
    let dir2 = compte(&c.ent, autre, "direction").await;
    let e = c.ent.depart_for_actor(autre, dir2, "direction", d.id).await.unwrap_err();
    assert!(est_introuvable(&e));
}

#[tokio::test]
async fn recap_execution_reprenable_et_acces_ferme() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P7: ENT_DATABASE_URL");
        return;
    };
    let mission = c.mission(-3, 60).await;
    let d = c.planifier(0, "fin_contrat").await.unwrap();
    assert_eq!(d.recap.missions, 1);
    let fait = c.ent.executer_depart_for_actor(c.etab, c.direction, "direction", d.id).await.unwrap();
    assert_eq!(fait.statut, "execute");
    assert_eq!(fait.recap.missions, 0);
    let au: Option<NaiveDate> = sqlx::query_scalar("SELECT au FROM ent_mission WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(mission)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(au, Some(c.jour));
    let (fin, motif): (Option<NaiveDate>, Option<String>) = sqlx::query_as(
        "SELECT au, motif_fin FROM ent_agent_engagement WHERE etablissement_id = $1 AND agent_id = $2",
    )
    .bind(c.etab)
    .bind(c.agent)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!(fin, Some(c.jour));
    assert_eq!(motif.as_deref(), Some("fin_contrat"));
    let etat = c.ent.acces_etat(c.etab, c.user).await.unwrap().expect("état d'accès");
    assert_eq!(etat.etat.as_str(), "ferme");
    // Déjà exécuté : ni deuxième exécution ni annulation.
    let e = c.ent.executer_depart_for_actor(c.etab, c.direction, "direction", d.id).await.unwrap_err();
    assert!(est_conflit(&e));
    let e = c.ent.annuler_depart_for_actor(c.etab, c.direction, "direction", d.id).await.unwrap_err();
    assert!(est_conflit(&e));
}

#[tokio::test]
async fn depart_futur_programme_la_fin_d_acces_et_annulation() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P7: ENT_DATABASE_URL");
        return;
    };
    let d = c.planifier(10, "mutation").await.unwrap();
    let annule = c.ent.annuler_depart_for_actor(c.etab, c.direction, "direction", d.id).await.unwrap();
    assert_eq!(annule.statut, "annule");
    let e = c.ent.executer_depart_for_actor(c.etab, c.direction, "direction", d.id).await.unwrap_err();
    assert!(est_conflit(&e));
    // Un nouveau départ est alors possible, et s'exécute en programmant la fin d'accès.
    let d2 = c.planifier(10, "mutation").await.unwrap();
    let fait = c.ent.executer_depart_for_actor(c.etab, c.direction, "direction", d2.id).await.unwrap();
    assert_eq!(fait.statut, "execute");
    let etat = c.ent.acces_etat(c.etab, c.user).await.unwrap().expect("état d'accès");
    assert_ne!(etat.etat.as_str(), "ferme", "l'accès reste ouvert jusqu'à la date de départ");
}

#[tokio::test]
async fn element_qui_commence_apres_le_depart_bloque() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P7: ENT_DATABASE_URL");
        return;
    };
    c.mission(30, 60).await;
    let d = c.planifier(5, "fin_contrat").await.unwrap();
    assert_eq!(d.recap.commencent_apres_depart, 1);
    let e = c.ent.executer_depart_for_actor(c.etab, c.direction, "direction", d.id).await.unwrap_err();
    assert!(est_conflit(&e));
}

#[tokio::test]
async fn deces_sans_motif_dans_l_evenement_et_gardes_sql() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P7: ENT_DATABASE_URL");
        return;
    };
    let d = c.planifier(0, "deces").await.unwrap();
    c.ent.executer_depart_for_actor(c.etab, c.direction, "direction", d.id).await.unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'personnel.parti' AND payload::text LIKE '%deces%'",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!(n, 0, "le motif décès ne sort pas dans l'événement");
    // Gardes : contenu figé, pas de suppression.
    let r = sqlx::query("UPDATE ent_agent_depart SET motif_fin = 'autre' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(d.id)
        .execute(c.ent.pool())
        .await;
    assert!(r.is_err());
    let r = sqlx::query("DELETE FROM ent_agent_depart WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(d.id)
        .execute(c.ent.pool())
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn depart_echu_s_applique_seul_sauf_blocage_ou_reglage() {
    let Some(c) = Cadre::nouveau().await else {
        eprintln!("skip P7: ENT_DATABASE_URL");
        return;
    };
    let d = c.planifier(0, "fin_contrat").await.unwrap();
    assert_eq!(c.ent.appliquer_departs_echus(c.etab).await.unwrap(), 0, "le dernier jour, rien ne bouge");
    // La veille : la garde SQL interdit de réécrire la date, on prépare la situation en la contournant.
    let recul = sqlx::query("UPDATE ent_agent_depart SET date_depart = date_depart - 1 WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(d.id);
    crate::tests_reglages_p28::forcer(&c.ent, recul).await;
    crate::tests_reglages_p28::regler(&c.ent, c.etab, c.direction, "personnels.depart_auto", serde_json::json!(false)).await;
    assert_eq!(c.ent.appliquer_departs_echus(c.etab).await.unwrap(), 0, "réglage décoché");
    crate::tests_reglages_p28::regler(&c.ent, c.etab, c.direction, "personnels.depart_auto", serde_json::json!(true)).await;
    assert_eq!(c.ent.appliquer_departs_echus(c.etab).await.unwrap(), 1);
    let fait = c.ent.depart_for_actor(c.etab, c.direction, "direction", d.id).await.unwrap();
    assert_eq!(fait.statut, "execute");
}
