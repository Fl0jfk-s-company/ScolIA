//! Socle 6, lot P16a : renouvellement d'un engagement en un geste (PRS-121, R-P9).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::{Duration, NaiveDate};
use domain_eleve::DomainError;
use ent_types::personnels_renouvellement::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-P16-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("p16-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id
}

struct Cadre {
    ent: PgEnt,
    etab: Uuid,
    jour: NaiveDate,
    direction: Uuid,
    user: Uuid,
    agent: Uuid,
    engagement: Uuid,
}

impl Cadre {
    async fn nouveau(fin_dans: i64) -> Option<Cadre> {
        let ent = connecter().await?;
        let etab = Uuid::new_v4();
        let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
        let direction = compte(&ent, etab, "direction").await;
        let user = compte(&ent, etab, "prof").await;
        let agent: Uuid = sqlx::query_scalar(
            "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND p.user_id = $2",
        )
        .bind(etab).bind(user).fetch_one(ent.pool()).await.unwrap();
        sqlx::query(
            "DELETE FROM ent_agent_engagement WHERE etablissement_id = $1 AND agent_id = $2",
        )
        .bind(etab)
        .bind(agent)
        .execute(ent.pool())
        .await
        .unwrap();
        let engagement = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, au, nature, employeur_type)
             VALUES ($1, $2, $3, $4, $5, 'contractuel', 'etat')",
        )
        .bind(engagement).bind(etab).bind(agent).bind(jour - Duration::days(100)).bind(jour + Duration::days(fin_dans))
        .execute(ent.pool()).await.unwrap();
        Some(Cadre {
            ent,
            etab,
            jour,
            direction,
            user,
            agent,
            engagement,
        })
    }
    async fn renouveler(
        &self,
        au: NaiveDate,
        apercu: bool,
    ) -> Result<RenouvellementDto, EntDbError> {
        self.ent
            .renouveler_engagement_for_actor(
                self.etab,
                self.direction,
                "direction",
                self.engagement,
                &RenouvelerEngagementBody { au, apercu },
            )
            .await
    }
}

#[tokio::test]
async fn renouvellement_apercu_puis_ecriture_sans_rupture() {
    let Some(c) = Cadre::nouveau(5).await else {
        return;
    };
    let nouvelle = c.jour + Duration::days(200);
    // Aperçu : rien n'est écrit.
    let a = c.renouveler(nouvelle, true).await.unwrap();
    assert!(!a.applique && !a.acces_rouvert);
    assert_eq!((a.au_avant, a.au), (c.jour + Duration::days(5), nouvelle));
    let au_bd: Option<NaiveDate> =
        sqlx::query_scalar("SELECT au FROM ent_agent_engagement WHERE id = $1")
            .bind(c.engagement)
            .fetch_one(c.ent.pool())
            .await
            .unwrap();
    assert_eq!(au_bd, Some(c.jour + Duration::days(5)));
    // Écriture : l'accès reste ouvert, la fin est décalée.
    let r = c.renouveler(nouvelle, false).await.unwrap();
    assert!(r.applique && !r.acces_rouvert);
    assert_eq!(r.acces_avant, "ouvert");
    assert_eq!(r.engagement.au, Some(nouvelle));
    // Une fin qui ne suit pas l'ancienne est refusée ; sans fin, rien à renouveler.
    let e = c
        .renouveler(c.jour + Duration::days(10), false)
        .await
        .unwrap_err();
    assert!(
        matches!(
            e,
            EntDbError::Refus(RefusMetier::Invalide, _)
                | EntDbError::Domain(DomainError::ValeurInvalide)
        ),
        "{e:?}"
    );
    // Droits : un prof ne renouvelle pas.
    let e = c
        .ent
        .renouveler_engagement_for_actor(
            c.etab,
            c.user,
            "prof",
            c.engagement,
            &RenouvelerEngagementBody {
                au: nouvelle + Duration::days(1),
                apercu: true,
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(e, EntDbError::Forbidden));
}

#[tokio::test]
async fn acces_ferme_depuis_moins_de_30_jours_rouvert_sans_invitation() {
    let Some(c) = Cadre::nouveau(-3).await else {
        return;
    };
    // La fin est passée de trois jours : l'accès est fermé (départ).
    c.ent
        .acces_fermer_for_actor(c.etab, c.direction, "direction", c.user, "fin_contrat")
        .await
        .unwrap();
    let a = c
        .renouveler(c.jour + Duration::days(60), true)
        .await
        .unwrap();
    assert_eq!(a.acces_avant, "ferme");
    let r = c
        .renouveler(c.jour + Duration::days(60), false)
        .await
        .unwrap();
    assert!(r.acces_rouvert);
    let etat = c.ent.acces_etat(c.etab, c.user).await.unwrap().unwrap();
    assert_eq!(etat.etat.as_str(), "ouvert");
    // Éléments en cours à l'ancienne date : comptés dans l'aperçu seulement (ici aucun).
    assert_eq!(r.a_renouveler, ARenouvelerDto::default());
    let _ = c.agent;
}

#[tokio::test]
async fn acces_ferme_depuis_plus_de_30_jours_reste_ferme() {
    let Some(c) = Cadre::nouveau(-45).await else {
        return;
    };
    c.ent
        .acces_fermer_for_actor(c.etab, c.direction, "direction", c.user, "fin_contrat")
        .await
        .unwrap();
    let r = c
        .renouveler(c.jour + Duration::days(60), false)
        .await
        .unwrap();
    assert!(!r.acces_rouvert);
    assert_eq!(
        c.ent
            .acces_etat(c.etab, c.user)
            .await
            .unwrap()
            .unwrap()
            .etat
            .as_str(),
        "ferme"
    );
}
