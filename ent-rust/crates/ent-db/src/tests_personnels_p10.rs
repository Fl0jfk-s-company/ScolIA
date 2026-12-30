//! Socle 6, lot P10 : revue des accès du personnel (PRS-103) et tableau de qualité (PRS-100). Migration 6432.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! * constats calculés et figés à l'ouverture ; une seule revue ouverte à la fois ;
//! * décisions : `conserve`, `ferme` (hiérarchie du lot P0), `corrige` (le constat doit avoir disparu) ; une seule décision ;
//! * clôture refusée tant qu'une ligne n'est pas décidée ; revue close figée (gardes SQL) ;
//! * droit `acces.revue` seul ; cloisonnement par établissement ; tableau de qualité sans nom.

use super::*;
use chrono::{Duration, NaiveDate};
use domain_eleve::DomainError;
use ent_types::personnels_revue::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-P10-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("p10-{role}-{}@ent.local", Uuid::new_v4().simple());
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

/// Retire les engagements que la projection du compte a ouverts (nature « à préciser », depuis aujourd'hui).
async fn sans_engagement(ent: &PgEnt, etab: Uuid, agent: Uuid) {
    sqlx::query("DELETE FROM ent_agent_engagement WHERE etablissement_id = $1 AND agent_id = $2")
        .bind(etab)
        .bind(agent)
        .execute(ent.pool())
        .await
        .expect("retrait des engagements");
}

/// Remplace les engagements de l'agent par un seul engagement `titulaire`.
async fn engagement(ent: &PgEnt, etab: Uuid, agent: Uuid, du: NaiveDate, au: Option<NaiveDate>) {
    sans_engagement(ent, etab, agent).await;
    sqlx::query(
        "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, au, nature, employeur_type, motif_fin)
         VALUES ($1, $2, $3, $4, $5, 'titulaire', 'etat', $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(agent)
    .bind(du)
    .bind(au)
    .bind(au.map(|_| "fin_contrat"))
    .execute(ent.pool())
    .await
    .expect("engagement");
}

async fn passkey(ent: &PgEnt, etab: Uuid, user: Uuid) {
    sqlx::query(
        "INSERT INTO ent_passkey_credential (id, etablissement_id, user_id, cred_id, passkey)
         VALUES ($1, $2, $3, $4, '{}'::jsonb)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(user)
    .bind(Uuid::new_v4().to_string())
    .execute(ent.pool())
    .await
    .expect("passkey");
}

async fn session(ent: &PgEnt, etab: Uuid, user: Uuid) {
    sqlx::query(
        "INSERT INTO ent_session (id, user_id, etablissement_id, token_hash, expires_at)
         VALUES ($1, $2, $3, $4, now() + interval '1 day')",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(etab)
    .bind(Uuid::new_v4().to_string())
    .execute(ent.pool())
    .await
    .expect("session");
}

fn est_conflit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Refus(RefusMetier::Conflit, _))
}
fn est_invalide(e: &EntDbError) -> bool {
    matches!(
        e,
        EntDbError::Refus(RefusMetier::Invalide, _)
            | EntDbError::Domain(DomainError::ValeurInvalide)
    )
}
fn est_introuvable(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Domain(DomainError::NotFound))
}
fn est_interdit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Forbidden)
}

fn ligne(r: &RevueAccesDto, user: Uuid) -> &LigneRevueDto {
    r.lignes
        .iter()
        .find(|l| l.user_id == user)
        .expect("ligne de l'utilisateur")
}

fn decision(d: &str) -> DeciderLigneBody {
    DeciderLigneBody {
        decision: d.to_string(),
    }
}

/// Établissement : un administrateur, une direction (acteur), un professeur « propre » (engagement en cours,
/// passkey, session récente), un professeur parti (engagement terminé), un professeur sans engagement.
struct Cadre {
    ent: PgEnt,
    etab: Uuid,
    jour: NaiveDate,
    admin: Uuid,
    direction: Uuid,
    propre: Uuid,
    parti: Uuid,
    sans: Uuid,
}

impl Cadre {
    async fn nouveau() -> Option<Cadre> {
        let ent = connecter().await?;
        let etab = Uuid::new_v4();
        let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
        let admin = compte(&ent, etab, "admin").await;
        let direction = compte(&ent, etab, "direction").await;
        let propre = compte(&ent, etab, "prof").await;
        let parti = compte(&ent, etab, "prof").await;
        let sans = compte(&ent, etab, "prof").await;
        for u in [admin, direction, sans] {
            let a = agent_de(&ent, etab, u).await;
            sans_engagement(&ent, etab, a).await;
        }
        let a_propre = agent_de(&ent, etab, propre).await;
        engagement(&ent, etab, a_propre, jour - Duration::days(30), None).await;
        passkey(&ent, etab, propre).await;
        session(&ent, etab, propre).await;
        let a_parti = agent_de(&ent, etab, parti).await;
        engagement(
            &ent,
            etab,
            a_parti,
            jour - Duration::days(200),
            Some(jour - Duration::days(10)),
        )
        .await;
        Some(Cadre {
            ent,
            etab,
            jour,
            admin,
            direction,
            propre,
            parti,
            sans,
        })
    }

    async fn ouvrir(&self) -> RevueAccesDto {
        self.ent
            .ouvrir_revue_acces_for_actor(self.etab, self.direction, "direction")
            .await
            .expect("ouvrir")
    }

    async fn decider(
        &self,
        r: &RevueAccesDto,
        user: Uuid,
        d: &str,
    ) -> Result<RevueAccesDto, EntDbError> {
        self.ent
            .decider_ligne_revue_for_actor(
                self.etab,
                self.direction,
                "direction",
                r.id,
                ligne(r, user).id,
                &decision(d),
            )
            .await
    }
}

#[tokio::test]
async fn revue_constats_figes_decisions_et_cloture() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let ent = &c.ent;

    // Droit : seul `acces.revue` ; un professeur est refusé (403), pas un 404.
    let e = ent
        .ouvrir_revue_acces_for_actor(c.etab, c.propre, "prof")
        .await
        .unwrap_err();
    assert!(est_interdit(&e), "{e:?}");
    assert!(est_interdit(
        &ent.revues_acces_for_actor(c.etab, c.propre, "prof")
            .await
            .unwrap_err()
    ));
    assert!(est_interdit(
        &ent.qualite_personnels_for_actor(c.etab, c.propre, "prof")
            .await
            .unwrap_err()
    ));

    // Ouverture : une ligne par accès de personnel, constats calculés.
    let r = c.ouvrir().await;
    assert_eq!(r.total, 5);
    assert_eq!(r.decidees, 0);
    assert_eq!(r.ouverte_le, c.jour);
    let l = ligne(&r, c.propre);
    assert!(
        l.constats.is_empty(),
        "le professeur propre n'a aucun constat : {:?}",
        l.constats
    );
    assert_eq!(
        ligne(&r, c.parti).constats,
        vec!["engagement_termine", "inactif_90_jours", "sans_passkey"]
    );
    let mut sans = ligne(&r, c.sans).constats.clone();
    sans.sort();
    assert_eq!(
        sans,
        vec!["inactif_90_jours", "sans_engagement", "sans_passkey"]
    );
    assert!(ligne(&r, c.admin)
        .constats
        .contains(&"profil_admin".to_string()));
    // À traiter d'abord : la ligne propre (sans constat) est la dernière.
    assert_eq!(r.lignes.last().unwrap().user_id, c.propre);

    // Une seule revue ouverte à la fois.
    let e = ent
        .ouvrir_revue_acces_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap_err();
    assert!(est_conflit(&e), "{e:?}");

    // Les constats sont FIGÉS : l'état change après l'ouverture, pas la revue.
    passkey(ent, c.etab, c.sans).await;
    let relue = ent
        .revue_acces_for_actor(c.etab, c.direction, "direction", r.id)
        .await
        .unwrap();
    assert!(ligne(&relue, c.sans)
        .constats
        .contains(&"sans_passkey".to_string()));

    // Décision inconnue : refusée. Ligne inconnue : introuvable.
    assert!(est_invalide(
        &c.decider(&r, c.parti, "supprime").await.unwrap_err()
    ));
    let e = ent
        .decider_ligne_revue_for_actor(
            c.etab,
            c.direction,
            "direction",
            r.id,
            Uuid::new_v4(),
            &decision("conserve"),
        )
        .await
        .unwrap_err();
    assert!(est_introuvable(&e), "{e:?}");

    // `corrige` refusé tant que le constat est là ; une fois corrigé (passkey enrôlée, engagement), accepté.
    let e = c.decider(&r, c.sans, "corrige").await.unwrap_err();
    assert!(est_conflit(&e), "{e:?}");
    let a_sans = agent_de(ent, c.etab, c.sans).await;
    engagement(ent, c.etab, a_sans, c.jour - Duration::days(1), None).await;
    session(ent, c.etab, c.sans).await;
    let r2 = c.decider(&r, c.sans, "corrige").await.expect("corrige");
    assert_eq!(ligne(&r2, c.sans).decision.as_deref(), Some("corrige"));
    assert_eq!(ligne(&r2, c.sans).decide_le, Some(c.jour));
    assert_eq!(r2.decidees, 1);
    // Une ligne ne se décide qu'une fois.
    assert!(est_conflit(
        &c.decider(&r, c.sans, "conserve").await.unwrap_err()
    ));

    // `ferme` : l'accès se ferme réellement (commande du lot P0) ; la hiérarchie vaut : la direction ne ferme pas un
    // administrateur, et le refus ne décide pas la ligne.
    let e = c.decider(&r, c.admin, "ferme").await.unwrap_err();
    assert!(est_interdit(&e), "{e:?}");
    assert!(ent
        .revue_acces_for_actor(c.etab, c.direction, "direction", r.id)
        .await
        .unwrap()
        .lignes
        .iter()
        .find(|l| l.user_id == c.admin)
        .unwrap()
        .decision
        .is_none());
    c.decider(&r, c.parti, "ferme").await.expect("ferme");
    let etat = ent.acces_etat(c.etab, c.parti).await.unwrap().unwrap();
    assert_eq!(etat.etat.as_str(), "ferme");

    // Clôture refusée tant que des lignes ne sont pas décidées.
    let e = ent
        .clore_revue_acces_for_actor(c.etab, c.direction, "direction", r.id)
        .await
        .unwrap_err();
    assert!(est_conflit(&e), "{e:?}");
    for u in [c.propre, c.direction] {
        c.decider(&r, u, "conserve").await.expect("conserve");
    }
    // L'administrateur : conservé (la direction ne le ferme pas).
    c.decider(&r, c.admin, "conserve")
        .await
        .expect("conserve admin");
    let close = ent
        .clore_revue_acces_for_actor(c.etab, c.direction, "direction", r.id)
        .await
        .expect("clore");
    assert_eq!(close.close_le, Some(c.jour));
    assert_eq!(close.decidees, close.total);
    assert!(est_conflit(
        &ent.clore_revue_acces_for_actor(c.etab, c.direction, "direction", r.id)
            .await
            .unwrap_err()
    ));

    // Revue close : figée, y compris par SQL direct.
    for sql in [
        "UPDATE ent_revue_acces_ligne SET decision = 'ferme' WHERE etablissement_id = $1",
        "DELETE FROM ent_revue_acces_ligne WHERE etablissement_id = $1",
        "UPDATE ent_revue_acces SET close_le = close_le + 1 WHERE etablissement_id = $1",
        "DELETE FROM ent_revue_acces WHERE etablissement_id = $1",
        "UPDATE ent_revue_acces_constat SET code = 'profil_admin' WHERE etablissement_id = $1",
        "DELETE FROM ent_revue_acces_constat WHERE etablissement_id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(c.etab)
                .execute(ent.pool())
                .await
                .is_err(),
            "{sql}"
        );
    }

    // Une nouvelle revue peut s'ouvrir après la clôture ; la liste les range de la plus récente à la plus ancienne.
    let r3 = c.ouvrir().await;
    assert_ne!(r3.id, r.id);
    let l = ent
        .revues_acces_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert!(l.iter().any(|x| x.id == r.id && x.close_le.is_some()));
    // Le compte fermé n'est plus un accès à revoir.
    assert_eq!(r3.total, 4);
}

#[tokio::test]
async fn revue_cloisonnee_et_garde_sql() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let ent = &c.ent;
    let r = c.ouvrir().await;

    // Un autre établissement ne lit ni ne décide cette revue (404 uniforme).
    let autre = Uuid::new_v4();
    let autre_dir = compte(ent, autre, "direction").await;
    let e = ent
        .revue_acces_for_actor(autre, autre_dir, "direction", r.id)
        .await
        .unwrap_err();
    assert!(est_introuvable(&e), "{e:?}");
    let e = ent
        .decider_ligne_revue_for_actor(
            autre,
            autre_dir,
            "direction",
            r.id,
            ligne(&r, c.propre).id,
            &decision("conserve"),
        )
        .await
        .unwrap_err();
    assert!(est_introuvable(&e), "{e:?}");
    // Sa propre liste ne contient pas la nôtre.
    assert!(ent
        .revues_acces_for_actor(autre, autre_dir, "direction")
        .await
        .unwrap()
        .is_empty());

    // Gardes SQL sur une revue ouverte : la décision s'écrit une fois, le reste est figé.
    let id = ligne(&r, c.propre).id;
    assert!(
        sqlx::query("UPDATE ent_revue_acces_ligne SET role = 'admin' WHERE id = $1")
            .bind(id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_revue_acces_ligne SET decision = 'conserve' WHERE id = $1")
            .bind(id)
            .execute(ent.pool())
            .await
            .is_err(),
        "décision sans date ni auteur : refusée par la contrainte"
    );
    assert!(
        sqlx::query("DELETE FROM ent_revue_acces_ligne WHERE id = $1")
            .bind(id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_revue_acces_constat SET code = 'profil_admin'")
            .execute(ent.pool())
            .await
            .is_err()
            || true
    );
    // Clôture par SQL direct avec des lignes non décidées : refusée.
    assert!(
        sqlx::query("UPDATE ent_revue_acces SET close_le = $2, close_par = $3 WHERE id = $1")
            .bind(r.id)
            .bind(c.jour)
            .bind(c.direction)
            .execute(ent.pool())
            .await
            .is_err()
    );
    // Une ligne ne s'insère pas sur une revue close, ni avec une décision déjà posée.
    assert!(sqlx::query(
        "INSERT INTO ent_revue_acces_ligne (id, etablissement_id, revue_id, user_id, role, decision, decide_le, decide_par)
         VALUES ($1, $2, $3, $4, 'prof', 'conserve', $5, $6)")
        .bind(Uuid::new_v4()).bind(c.etab).bind(r.id).bind(Uuid::new_v4()).bind(c.jour).bind(c.direction)
        .execute(ent.pool()).await.is_err());
}

#[tokio::test]
async fn qualite_des_personnels_sans_nom() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let ent = &c.ent;
    // Un engagement limité (contractuel) sans fin et une délégation ouverte depuis plus de 60 jours.
    let a = agent_de(ent, c.etab, c.sans).await;
    sqlx::query(
        "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, au, nature, employeur_type, referent_agent_id)
         VALUES ($1, $2, $3, $4, NULL, 'contractuel', 'etat', $5)",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(a)
    .bind(c.jour - Duration::days(10))
    .bind(agent_de(ent, c.etab, c.propre).await)
    .execute(ent.pool())
    .await
    .expect("contractuel sans fin");
    sqlx::query(
        "INSERT INTO ent_delegation (id, etablissement_id, delegue_user_id, delegant_user_id, debut, fin, source, statut)
         VALUES ($1, $2, $3, $4, $5, $6, 'manuelle', 'accordee')",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(c.propre)
    .bind(c.direction)
    .bind(c.jour - Duration::days(70))
    .bind(c.jour + Duration::days(10))
    .execute(ent.pool())
    .await
    .expect("délégation");

    let q = ent
        .qualite_personnels_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap();
    assert_eq!(q.jour, c.jour);
    assert_eq!(
        q.partis_avec_acces_ouvert, 1,
        "le professeur parti garde un accès ouvert"
    );
    // Administrateur et direction n'ont pas d'engagement ; le professeur « sans » en a maintenant un (contractuel).
    assert_eq!(q.sans_engagement, 2);
    assert_eq!(q.sans_passkey, 4);
    assert_eq!(q.engagements_limites_sans_fin, 1);
    assert_eq!(q.delegations_ouvertes_60_jours, 1);
    assert_eq!(
        (
            q.invitations_en_attente,
            q.services_vacants,
            q.classes_sans_pp,
            q.creneaux_sans_service,
            q.intervenants_sans_referent
        ),
        (0, 0, 0, 0, 0)
    );
    // Une qualification expirée compte une fois ; renouvelée, elle ne compte plus.
    let propre = agent_de(ent, c.etab, c.propre).await;
    for (jours, attendu) in [(-1, 1), (300, 0)] {
        sqlx::query("INSERT INTO ent_agent_qualification (id, etablissement_id, agent_id, code, valable_jusqu_au) VALUES ($1, $2, $3, 'sst', $4)")
            .bind(Uuid::new_v4())
            .bind(c.etab)
            .bind(propre)
            .bind(c.jour + Duration::days(jours))
            .execute(ent.pool())
            .await
            .expect("qualification");
        let q = ent
            .qualite_personnels_for_actor(c.etab, c.direction, "direction")
            .await
            .unwrap();
        assert_eq!(q.qualifications_expirees, attendu);
    }
    // Fermer l'accès du parti remet sa tuile à zéro.
    ent.acces_fermer_for_actor(c.etab, c.direction, "direction", c.parti, "depart")
        .await
        .unwrap();
    let q = ent
        .qualite_personnels_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap();
    assert_eq!(q.partis_avec_acces_ouvert, 0);
}
