//! Socle 34 S12 / socle 35 : reprise de l'ancien suivi d'accompagnement (tables 212) vers les dossiers, accompagnements et
//! réunions de l'inclusion, **avec aperçu puis confirmation** (empreinte), idempotente et non destructive (les tables
//! d'origine ne sont ni modifiées ni vidées). Et les personnes proposables aux écrans des réunions et des accompagnants.
//!
//! Aucun libellé ni compte rendu n'est servi par l'aperçu (données de santé). L'accompagnant d'une affectation ancienne
//! (saisie par son nom) est **désigné par une personne**, jamais rapproché automatiquement (MIG-5).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inclusion_in1::{evenement, inc_tracer};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const TYPES: [&str; 3] = ["individuelle", "mutualisee", "collective"];

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DispositifAReprendre {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub kind: String,
    pub date_revision: Option<NaiveDate>,
    /// Un dossier est déjà ouvert sur la même piste : on le relie, sans en créer un second.
    pub dossier_existant: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AeshAReprendre {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub aesh_nom: String,
    pub heures_hebdo: Option<i16>,
    pub date_debut: NaiveDate,
    /// Fin prévue saisie à l'époque : l'accompagnement repris est sans terme, à clore à cette date.
    pub date_fin: Option<NaiveDate>,
    /// Agent du compte saisi à l'époque, s'il y en avait un : proposé, jamais appliqué sans confirmation.
    pub agent_propose: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ReunionAReprendre {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub kind: String,
    pub date_reunion: NaiveDate,
    pub statut: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentProposable {
    pub id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApercuReprise {
    pub dispositifs: Vec<DispositifAReprendre>,
    pub aesh: Vec<AeshAReprendre>,
    pub reunions: Vec<ReunionAReprendre>,
    /// Dispositifs actifs que les nouveaux écrans ne reprennent pas (ULIS, autre, GEVA-Sco, PAI).
    pub non_couverts: i64,
    pub agents: Vec<AgentProposable>,
    /// À renvoyer telle quelle pour appliquer : la liste n'a pas changé entre l'aperçu et la confirmation.
    pub empreinte: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChoixAesh {
    pub affectation_id: Uuid,
    pub agent_id: Uuid,
    pub type_accompagnement: String,
    pub minutes_notifiees: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AppliquerReprise {
    pub empreinte: String,
    #[serde(default)]
    pub dossiers: bool,
    #[serde(default)]
    pub reunions: bool,
    /// Seules les affectations désignées ici sont reprises.
    #[serde(default)]
    pub aesh: Vec<ChoixAesh>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RepriseFaite {
    pub dossiers: i64,
    pub aesh: i64,
    pub reunions: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct FamilleConvocable {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidats {
    pub agents: Vec<AgentProposable>,
    /// Comptes des responsables de l'élève (le serveur revérifie l'autorité à la convocation).
    pub famille: Vec<FamilleConvocable>,
    pub eleve_user_id: Option<Uuid>,
}

async fn agents(conn: &mut PgConnection, etab: Uuid) -> Result<Vec<AgentProposable>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT g.id, p.nom || ' ' || coalesce(p.prenom, '') FROM ent_agent g
           JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
          WHERE g.etablissement_id = $1 AND g.fusionne_dans_agent_id IS NULL AND p.user_id IS NOT NULL
          ORDER BY p.nom, p.prenom LIMIT 1000")
        .bind(etab).fetch_all(conn).await.map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, nom)| AgentProposable { id, nom })
        .collect())
}

fn piste(kind: &str) -> &'static str {
    match kind {
        "pps" => "mdph",
        "pap" => "pap",
        _ => "ppre",
    }
}

/// Lit ce qui reste à reprendre : élèves actifs, sauf un élève protégé dont l'acteur ne voit pas la fiche.
async fn lire(
    ent: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
) -> Result<ApercuReprise, EntDbError> {
    let jour = jour_etab(&mut *conn, etab).await?;
    let mut dispositifs: Vec<DispositifAReprendre> = sqlx::query_as(
        "SELECT d.id, d.eleve_id, e.nom, e.prenom, d.kind, d.date_revision,
                EXISTS (SELECT 1 FROM ent_inc_dossier i WHERE i.etablissement_id = d.etablissement_id AND i.eleve_id = d.eleve_id
                          AND i.etape <> 'clos' AND i.piste = CASE d.kind WHEN 'pps' THEN 'mdph' ELSE d.kind END) AS dossier_existant
           FROM ent_eleve_dispositif d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
          WHERE d.etablissement_id = $1 AND e.status = 'actif' AND d.statut = 'actif' AND d.kind IN ('ppre', 'pap', 'pps')
            AND (d.date_fin IS NULL OR d.date_fin >= $2)
            AND NOT EXISTS (SELECT 1 FROM ent_inc_reprise r WHERE r.etablissement_id = d.etablissement_id AND r.source = 'dispositif' AND r.source_id = d.id)
          ORDER BY e.nom, e.prenom, d.id LIMIT 2000")
        .bind(etab).bind(jour).fetch_all(&mut *conn).await.map_err(db)?;
    let mut aesh: Vec<AeshAReprendre> = sqlx::query_as(
        "SELECT f.id, f.eleve_id, e.nom, e.prenom, f.aesh_nom, f.heures_hebdo, f.date_debut, f.date_fin,
                (SELECT g.id FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
                  WHERE g.etablissement_id = f.etablissement_id AND g.fusionne_dans_agent_id IS NULL AND p.user_id = f.aesh_user_id
                  ORDER BY g.id LIMIT 1) AS agent_propose
           FROM ent_aesh_affectation f JOIN ent_eleve e ON e.etablissement_id = f.etablissement_id AND e.id = f.eleve_id
          WHERE f.etablissement_id = $1 AND e.status = 'actif' AND (f.date_fin IS NULL OR f.date_fin >= $2)
            AND NOT EXISTS (SELECT 1 FROM ent_inc_reprise r WHERE r.etablissement_id = f.etablissement_id AND r.source = 'aesh' AND r.source_id = f.id)
          ORDER BY e.nom, e.prenom, f.id LIMIT 2000")
        .bind(etab).bind(jour).fetch_all(&mut *conn).await.map_err(db)?;
    let mut reunions: Vec<ReunionAReprendre> = sqlx::query_as(
        "SELECT m.id, m.eleve_id, e.nom, e.prenom, m.kind, m.date_reunion, m.statut
           FROM ent_equipe_reunion m JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id AND e.id = m.eleve_id
          WHERE m.etablissement_id = $1 AND e.status = 'actif'
            AND NOT EXISTS (SELECT 1 FROM ent_inc_reprise r WHERE r.etablissement_id = m.etablissement_id AND r.source = 'reunion' AND r.source_id = m.id)
          ORDER BY e.nom, e.prenom, m.date_reunion, m.id LIMIT 2000")
        .bind(etab).fetch_all(&mut *conn).await.map_err(db)?;
    let non_couverts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_eleve_dispositif WHERE etablissement_id = $1 AND statut = 'actif' AND kind NOT IN ('ppre', 'pap', 'pps')")
        .bind(etab).fetch_one(&mut *conn).await.map_err(db)?;
    let ids: Vec<Uuid> = dispositifs
        .iter()
        .map(|x| x.eleve_id)
        .chain(aesh.iter().map(|x| x.eleve_id))
        .chain(reunions.iter().map(|x| x.eleve_id))
        .collect();
    let caches = ent
        .eleves_caches_au_tiers_conn(&mut *conn, etab, acteur, role, &ids)
        .await?;
    dispositifs.retain(|x| !caches.contains(&x.eleve_id));
    aesh.retain(|x| !caches.contains(&x.eleve_id));
    reunions.retain(|x| !caches.contains(&x.eleve_id));
    let mut h = Sha256::new();
    for d in &dispositifs {
        h.update(format!("d:{}:{:?};", d.id, d.date_revision));
    }
    for a in &aesh {
        h.update(format!("a:{};", a.id));
    }
    for m in &reunions {
        h.update(format!("r:{}:{};", m.id, m.statut));
    }
    let empreinte = h.finalize().iter().map(|o| format!("{o:02x}")).collect();
    let agents = agents(conn, etab).await?;
    Ok(ApercuReprise {
        dispositifs,
        aesh,
        reunions,
        non_couverts,
        agents,
        empreinte,
    })
}

async fn marquer(
    conn: &mut PgConnection,
    etab: Uuid,
    source: &str,
    source_id: Uuid,
    cible: Uuid,
    eleve: Uuid,
    par: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_inc_reprise (id, etablissement_id, source, source_id, cible_id, eleve_id, par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(Uuid::new_v4()).bind(etab).bind(source).bind(source_id).bind(cible).bind(eleve).bind(par)
        .execute(conn).await.map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Ce qui reste à reprendre : gestionnaires de l'inclusion, lecture tracée élève par élève.
    pub async fn inclusion_reprise_apercu_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ApercuReprise, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let a = lire(self, &mut tx, etab, acteur, role).await?;
        let vus: Vec<Uuid> = a
            .dispositifs
            .iter()
            .map(|x| x.eleve_id)
            .chain(a.aesh.iter().map(|x| x.eleve_id))
            .chain(a.reunions.iter().map(|x| x.eleve_id))
            .collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(a)
    }

    /// Applique la reprise prévisualisée, en une seule transaction. Rien n'est écrit si la liste a changé.
    pub async fn inclusion_reprise_appliquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        a: AppliquerReprise,
    ) -> Result<RepriseFaite, EntDbError> {
        for c in &a.aesh {
            if !TYPES.contains(&c.type_accompagnement.as_str())
                || !(0..=3600).contains(&c.minutes_notifiees)
            {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Accompagnant : type et minutes par semaine (0 à 3600) à préciser.",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        // Deux reprises simultanées ne se croisent pas.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 3512))")
            .bind(etab.to_string())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let apercu = lire(self, &mut tx, etab, acteur, role).await?;
        if apercu.empreinte != a.empreinte {
            return Err(refus(
                RefusMetier::Conflit,
                "La liste a changé depuis l'aperçu : relisez-la avant de confirmer.",
            ));
        }
        let mut fait = RepriseFaite::default();
        if a.dossiers {
            for d in &apercu.dispositifs {
                // Même verrou que l'ouverture d'un dossier.
                sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 3502))")
                    .bind(format!("{etab}:{}", d.eleve_id))
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                let p = piste(&d.kind);
                let existant: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM ent_inc_dossier WHERE etablissement_id = $1 AND eleve_id = $2 AND piste = $3 AND etape <> 'clos' FOR UPDATE")
                    .bind(etab).bind(d.eleve_id).bind(p).fetch_optional(&mut *tx).await.map_err(db)?;
                let dossier = match existant {
                    Some(id) => {
                        // La date de révision ancienne ne remplace jamais une échéance déjà posée.
                        sqlx::query("UPDATE ent_inc_dossier SET echeance = $3, version = version + 1
                                      WHERE etablissement_id = $1 AND id = $2 AND echeance IS NULL AND $3::date IS NOT NULL")
                            .bind(etab).bind(id).bind(d.date_revision).execute(&mut *tx).await.map_err(db)?;
                        id
                    }
                    None => {
                        let id = Uuid::new_v4();
                        sqlx::query("INSERT INTO ent_inc_dossier (id, etablissement_id, eleve_id, piste, echeance, ouvert_par) VALUES ($1, $2, $3, $4, $5, $6)")
                            .bind(id).bind(etab).bind(d.eleve_id).bind(p).bind(d.date_revision).bind(acteur)
                            .execute(&mut *tx).await.map_err(db)?;
                        sqlx::query("INSERT INTO ent_inc_dossier_etape (id, etablissement_id, dossier_id, etape, par) VALUES ($1, $2, $3, 'preparation', $4)")
                            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
                        id
                    }
                };
                marquer(
                    &mut tx,
                    etab,
                    "dispositif",
                    d.id,
                    dossier,
                    d.eleve_id,
                    acteur,
                )
                .await?;
                inc_tracer(
                    &mut tx,
                    etab,
                    acteur,
                    role,
                    Some(d.eleve_id),
                    "dossier",
                    "creer",
                )
                .await?;
                fait.dossiers += 1;
            }
        }
        for c in &a.aesh {
            let source = apercu
                .aesh
                .iter()
                .find(|x| x.id == c.affectation_id)
                .ok_or_else(introuvable)?;
            if !apercu.agents.iter().any(|g| g.id == c.agent_id) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Choisissez un agent disposant d'un compte.",
                ));
            }
            let id = Uuid::new_v4();
            let jour = crate::sante_s2c::jour_etab(&mut tx, etab).await?;
            crate::inclusion_in4a::clore_remplacements_echus(&mut tx, etab, jour).await?;
            // Déjà repris pour le même couple (deux anciennes lignes) : on relie à l'accompagnement en cours.
            let existant: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_inc_accompagnement WHERE etablissement_id = $1 AND eleve_id = $2 AND agent_id = $3 AND au IS NULL")
                .bind(etab).bind(source.eleve_id).bind(c.agent_id).fetch_optional(&mut *tx).await.map_err(db)?;
            let cible = match existant {
                Some(x) => x,
                None => {
                    sqlx::query("INSERT INTO ent_inc_accompagnement (id, etablissement_id, eleve_id, agent_id, type, minutes_notifiees, du, cree_par)
                                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
                        .bind(id).bind(etab).bind(source.eleve_id).bind(c.agent_id).bind(&c.type_accompagnement)
                        .bind(c.minutes_notifiees).bind(source.date_debut).bind(acteur).execute(&mut *tx).await.map_err(db)?;
                    evenement(
                        &mut tx,
                        etab,
                        crate::inclusion_in4a::types::AFFECTE,
                        id,
                        Some(source.eleve_id),
                        acteur,
                    )
                    .await?;
                    id
                }
            };
            marquer(
                &mut tx,
                etab,
                "aesh",
                source.id,
                cible,
                source.eleve_id,
                acteur,
            )
            .await?;
            // L'ancien écran ne renseignait pas le compte : sans ligne en regard, l'AESH désigné ne verrait rien ailleurs.
            crate::inclusion_in4a::tenir_en_regard(
                &mut tx,
                etab,
                &crate::inclusion_in4a::EnRegard {
                    eleve: source.eleve_id,
                    agent: c.agent_id,
                    heures: source.heures_hebdo,
                    du: source.date_debut,
                    au: source.date_fin,
                    acteur,
                    accompagnement: cible,
                    ancien: Some(source.id),
                },
            )
            .await?;
            inc_tracer(
                &mut tx,
                etab,
                acteur,
                role,
                Some(source.eleve_id),
                "accompagnement",
                "creer",
            )
            .await?;
            fait.aesh += 1;
        }
        if a.reunions {
            let champs = self.infirmerie_repo().champs();
            for m in &apercu.reunions {
                let (dispositif, stocke): (Option<Uuid>, String) = sqlx::query_as(
                    "SELECT dispositif_id, compte_rendu FROM ent_equipe_reunion WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(m.id).fetch_one(&mut *tx).await.map_err(db)?;
                // Rattachée au dossier repris du même dispositif, s'il y en a un.
                let dossier: Option<Uuid> = sqlx::query_scalar(
                    "SELECT cible_id FROM ent_inc_reprise WHERE etablissement_id = $1 AND source = 'dispositif' AND source_id = $2 AND eleve_id = $3")
                    .bind(etab).bind(dispositif).bind(m.eleve_id).fetch_optional(&mut *tx).await.map_err(db)?;
                let id = Uuid::new_v4();
                let nature = if m.kind == "equipe_suivi" {
                    "ess"
                } else {
                    "equipe_educative"
                };
                sqlx::query("INSERT INTO ent_inc_reunion (id, etablissement_id, eleve_id, dossier_id, nature, jour, cree_par)
                             VALUES ($1, $2, $3, $4, $5, $6, $7)")
                    .bind(id).bind(etab).bind(m.eleve_id).bind(dossier).bind(nature).bind(m.date_reunion).bind(acteur)
                    .execute(&mut *tx).await.map_err(db)?;
                match m.statut.as_str() {
                    "tenue" => {
                        sqlx::query("UPDATE ent_inc_reunion SET statut = 'tenue', tenue_le = now() WHERE etablissement_id = $1 AND id = $2")
                            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
                        let texte =
                            champs.ouvrir("ent_equipe_reunion", "compte_rendu", m.id, &stocke)?;
                        if !texte.trim().is_empty() {
                            // La base borne à 24 000 caractères scellés : un long texte part en plusieurs compléments.
                            let lettres: Vec<char> = texte.chars().collect();
                            for morceau in lettres.chunks(4000) {
                                let cid = Uuid::new_v4();
                                let scelle = champs.sceller(
                                    "ent_inc_reunion_compte_rendu",
                                    "texte",
                                    cid,
                                    &morceau.iter().collect::<String>(),
                                )?;
                                sqlx::query("INSERT INTO ent_inc_reunion_compte_rendu (id, etablissement_id, reunion_id, par, texte, le)
                                             VALUES ($1, $2, $3, $4, $5, clock_timestamp())")
                                    .bind(cid).bind(etab).bind(id).bind(acteur).bind(scelle).execute(&mut *tx).await.map_err(db)?;
                            }
                        }
                    }
                    "annulee" => {
                        sqlx::query("UPDATE ent_inc_reunion SET statut = 'annulee', annulee_motif = 'autre' WHERE etablissement_id = $1 AND id = $2")
                            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
                    }
                    _ => {}
                }
                marquer(&mut tx, etab, "reunion", m.id, id, m.eleve_id, acteur).await?;
                inc_tracer(
                    &mut tx,
                    etab,
                    acteur,
                    role,
                    Some(m.eleve_id),
                    "reunion",
                    "creer",
                )
                .await?;
                fait.reunions += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(fait)
    }

    /// Personnes proposables aux écrans des réunions et des accompagnants (gestionnaires seulement).
    pub async fn inclusion_candidats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Candidats, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let agents = agents(&mut tx, etab).await?;
        let mut famille = Vec::new();
        let mut eleve_user_id = None;
        if let Some(e) = eleve {
            self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, e)
                .await?;
            let comptes: Vec<FamilleConvocable> = sqlx::query_as(
                "SELECT DISTINCT l.user_id, coalesce(u.display_name, u.email) AS nom
                   FROM ent_eleve_lien_famille l JOIN ent_user u ON u.id = l.user_id
                  WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale ORDER BY 2")
                .bind(etab).bind(e).fetch_all(&mut *tx).await.map_err(db)?;
            inc_tracer(&mut tx, etab, acteur, role, Some(e), "reunion", "lister").await?;
            for c in comptes {
                if self
                    .parent_titulaire_eleve_mineur(etab, c.user_id, e)
                    .await?
                {
                    famille.push(c);
                }
            }
            eleve_user_id = sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
                .bind(etab).bind(e).fetch_optional(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(Candidats {
            agents,
            famille,
            eleve_user_id,
        })
    }
}
