//! Personnels, lot P8 : vœux, scénarios et propositions de répartition, publication prévisionnelle
//! (`06_PERSONNELS.md` §8.5 ; PRS-51, PRS-127 à PRS-129 ; R-P17 ; migration 7022).
//!
//! * **Vœux** : la direction date la campagne ; chacun dépose et ne voit que les siens ; le coordinateur lit ceux de sa
//!   discipline, la direction tout.
//! * **Scénario** : un jeu d'affectations sur les services `prevu` de l'année. Plusieurs brouillons, un seul retenu.
//!   Une **proposition** est le scénario d'un coordinateur, borné à sa discipline, que la direction arbitre.
//!   Rien ne change dans la répartition tant que rien n'est retenu.
//! * **Publication** : chacun lit ses cours à venir, marqués prévisionnels, sans élève et sans droit de saisie. Ce qui
//!   change ensuite est signalé à l'intéressé (une fois par jour au plus) et montré comme tel.
//!
//! La discipline d'un coordinateur vient de sa mission en cours, jamais d'une saisie de l'écran.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::types;
use ent_types::personnels_missions::code_discipline;
use ent_types::personnels_prevision::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::acces_controle::comptes_avec_action;
use crate::dossier_personnes::aujourdhui_tx;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::personnels::{
    agent_du_user_tx, conflit, db, ecriture, introuvable, invalide, journal_tx,
};
use crate::personnels_repartition::{agent_disponible_tx, annee_tx};
use crate::personnels_services::{inserer_intervention_tx, publier_service_tx};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const KIND_REPARTITION: &str = "service.prevision";
const SCENARIOS_MAX: i64 = 40;

/// Ce que l'appelant voit de la préparation.
#[derive(Clone, Debug, PartialEq)]
enum Regard {
    Direction,
    /// Fiche du coordinateur et codes de ses disciplines.
    Coordinateur(Uuid, Vec<String>),
}

pub(crate) fn texte(
    s: Option<&str>,
    max: usize,
    trop_long: &'static str,
) -> Result<Option<String>, EntDbError> {
    let Some(t) = s.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if t.chars().count() > max {
        return Err(invalide(trop_long));
    }
    Ok(Some(t.to_string()))
}

pub(crate) fn nombre(h: Option<f64>, max: f64) -> Result<(), EntDbError> {
    match h {
        Some(v) if !v.is_finite() || v < 0.0 || v > max => {
            Err(invalide("Nombre d'heures hors limites."))
        }
        _ => Ok(()),
    }
}

pub(crate) async fn nom_annee_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<String, EntDbError> {
    sqlx::query_scalar(
        "SELECT libelle FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Une année clôturée ne se prépare plus.
async fn annee_ouverte_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<crate::personnels_repartition::Annee, EntDbError> {
    let a = annee_tx(conn, etab, annee).await?;
    if a.statut == "cloturee" {
        return Err(conflit("Cette année est clôturée."));
    }
    Ok(a)
}

/// Disciplines que l'agent coordonne au jour dit (mission « Coordinateur de discipline »).
async fn disciplines_coordonnees_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    jour: NaiveDate,
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT p.discipline_code
           FROM ent_mission m
           JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'coordinateur_discipline'
           JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
          WHERE m.etablissement_id = $1 AND m.agent_id = $2 AND m.annule_le IS NULL
            AND m.du <= $3 AND (m.au IS NULL OR m.au >= $3) AND p.nature = 'discipline'
          ORDER BY 1",
    )
    .bind(etab)
    .bind(agent)
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Matières d'une discipline : code, libellé, famille ou matière mère portant ce code, ou rattachement par les fiches.
async fn matieres_des_disciplines_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    codes: &[String],
) -> Result<Vec<Uuid>, EntDbError> {
    let l: Vec<(Uuid, String, String, Option<String>, Option<String>, Option<String>, Vec<String>)> = sqlx::query_as(
        "SELECT m.id, m.code, m.libelle, m.famille, mere.code, mere.libelle,
                coalesce((SELECT array_agg(DISTINCT d.code_discipline_poste) FROM ent_agent_discipline d
                           WHERE d.etablissement_id = m.etablissement_id AND d.matiere_id = m.id
                             AND d.annule_le IS NULL AND d.code_discipline_poste IS NOT NULL), '{}')
           FROM ent_matiere m
           LEFT JOIN ent_matiere mere ON mere.etablissement_id = m.etablissement_id AND mere.id = m.parent_id
          WHERE m.etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let est = |s: &str| codes.contains(&code_discipline(s));
    Ok(l.into_iter()
        .filter(|(_, code, libelle, famille, mc, ml, postes)| {
            est(code)
                || est(libelle)
                || [famille, mc, ml].into_iter().flatten().any(|s| est(s))
                || postes.iter().any(|p| codes.contains(p) || est(p))
        })
        .map(|l| l.0)
        .collect())
}

/// Enseignants en poste au jour dit ; bornés à des matières si elles sont données.
async fn enseignants_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    matieres: Option<&[Uuid]>,
) -> Result<Vec<ReferenceDto>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT a.id, btrim(coalesce(p.prenom || ' ', '') || p.nom)
           FROM ent_agent a
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL
            AND EXISTS (SELECT 1 FROM ent_agent_engagement e
                         WHERE e.etablissement_id = $1 AND e.agent_id = a.id AND e.annule_le IS NULL
                           AND (e.au IS NULL OR e.au >= $2))
            AND (EXISTS (SELECT 1 FROM ent_agent_discipline d
                          WHERE d.etablissement_id = $1 AND d.agent_id = a.id AND d.annule_le IS NULL
                            AND (d.au IS NULL OR d.au >= $2) AND ($3::uuid[] IS NULL OR d.matiere_id = ANY($3)))
              OR EXISTS (SELECT 1 FROM ent_service_intervenant i
                           JOIN ent_service_enseignement s ON s.etablissement_id = i.etablissement_id AND s.id = i.service_id
                          WHERE i.etablissement_id = $1 AND i.agent_id = a.id AND i.annule_le IS NULL AND i.saisie
                            AND (i.au IS NULL OR i.au >= $2) AND s.etat IN ('prevu', 'ouvert')
                            AND ($3::uuid[] IS NULL OR s.matiere_id = ANY($3))))
          ORDER BY lower(p.nom), lower(coalesce(p.prenom, '')), a.id",
    )
    .bind(etab)
    .bind(jour)
    .bind(matieres)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, libelle)| ReferenceDto { id, libelle })
        .collect())
}

async fn niveaux_et_matieres_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<(Vec<ReferenceDto>, Vec<ReferenceDto>), EntDbError> {
    let r = |l: Vec<(Uuid, String)>| {
        l.into_iter()
            .map(|(id, libelle)| ReferenceDto { id, libelle })
            .collect()
    };
    let n: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, libelle FROM ent_niveau WHERE etablissement_id = $1 ORDER BY ordre, libelle, id")
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let m: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, libelle FROM ent_matiere WHERE etablissement_id = $1 AND archivee_le IS NULL ORDER BY lower(libelle), id",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok((r(n), r(m)))
}

// ───────────────────────────── Vœux ─────────────────────────────

#[derive(sqlx::FromRow)]
struct LigneCampagne {
    annee_id: Uuid,
    annee: String,
    ouverte_du: NaiveDate,
    ouverte_au: NaiveDate,
    consigne: Option<String>,
    statut: String,
}

impl LigneCampagne {
    fn dto(self, jour: NaiveDate) -> CampagneVoeuxDto {
        CampagneVoeuxDto {
            ouverte: self.statut != "cloturee"
                && self.ouverte_du <= jour
                && jour <= self.ouverte_au,
            annee_id: self.annee_id,
            annee: self.annee,
            ouverte_du: self.ouverte_du,
            ouverte_au: self.ouverte_au,
            consigne: self.consigne,
        }
    }
}

async fn campagnes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<Uuid>,
) -> Result<Vec<LigneCampagne>, EntDbError> {
    sqlx::query_as(
        "SELECT c.annee_id, y.libelle AS annee, c.ouverte_du, c.ouverte_au, c.consigne, y.statut
           FROM ent_voeu_campagne c
           JOIN ent_annee_scolaire y ON y.etablissement_id = c.etablissement_id AND y.id = c.annee_id
          WHERE c.etablissement_id = $1 AND ($2::uuid IS NULL OR c.annee_id = $2)
          ORDER BY y.date_debut",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(conn)
    .await
    .map_err(db)
}

#[derive(sqlx::FromRow)]
struct LigneVoeu {
    annee_id: Uuid,
    agent_id: Uuid,
    agent: String,
    niveau_ids: Vec<Uuid>,
    matiere_ids: Vec<Uuid>,
    options: Option<String>,
    heures_sup_acceptees: Option<f64>,
    commentaire: Option<String>,
    depose_le: DateTime<Utc>,
}

impl LigneVoeu {
    fn dto(self, niveaux: &[ReferenceDto], matieres: &[ReferenceDto]) -> VoeuDto {
        let choisir = |ids: &[Uuid], liste: &[ReferenceDto]| {
            liste
                .iter()
                .filter(|r| ids.contains(&r.id))
                .cloned()
                .collect()
        };
        VoeuDto {
            niveaux: choisir(&self.niveau_ids, niveaux),
            matieres: choisir(&self.matiere_ids, matieres),
            agent_id: self.agent_id,
            agent: self.agent,
            options: self.options,
            heures_sup_acceptees: self.heures_sup_acceptees,
            commentaire: self.commentaire,
            depose_le: self.depose_le,
        }
    }
}

async fn voeux_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<Uuid>,
    agents: Option<&[Uuid]>,
) -> Result<Vec<LigneVoeu>, EntDbError> {
    sqlx::query_as(
        "SELECT v.annee_id, v.agent_id, btrim(coalesce(p.prenom || ' ', '') || p.nom) AS agent, v.niveau_ids, v.matiere_ids,
                v.options, v.heures_sup_acceptees::float8 AS heures_sup_acceptees, v.commentaire, v.depose_le
           FROM ent_agent_voeu_service v
           JOIN ent_agent a ON a.etablissement_id = v.etablissement_id AND a.id = v.agent_id
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE v.etablissement_id = $1 AND ($2::uuid IS NULL OR v.annee_id = $2)
            AND ($3::uuid[] IS NULL OR v.agent_id = ANY($3))
          ORDER BY lower(p.nom), lower(coalesce(p.prenom, '')), a.id",
    )
    .bind(etab)
    .bind(annee)
    .bind(agents)
    .fetch_all(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    async fn regard_repartition(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Regard, EntDbError> {
        if self
            .a_action_etablissement(etab, actor, role, Action::ServicesVoeux)
            .await?
        {
            return Ok(Regard::Direction);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let Some(agent) = agent_du_user_tx(&mut tx, etab, actor).await? else {
            return Err(EntDbError::Forbidden);
        };
        let codes = disciplines_coordonnees_tx(&mut tx, etab, agent, jour).await?;
        if codes.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        Ok(Regard::Coordinateur(agent, codes))
    }

    /// PRS-127 : ouvre la campagne de vœux d'une année, ou en change les dates et la consigne.
    pub async fn voeux_ouvrir_campagne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
        b: &OuvrirCampagneBody,
    ) -> Result<CampagneVoeuxDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesVoeux)
            .await?;
        if b.ouverte_au < b.ouverte_du {
            return Err(invalide("La fin précède le début."));
        }
        if (b.ouverte_au - b.ouverte_du).num_days() > 200 {
            return Err(invalide("Une campagne dure 200 jours au plus."));
        }
        let consigne = texte(
            b.consigne.as_deref(),
            1000,
            "La consigne dépasse 1 000 caractères.",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_ouverte_tx(&mut tx, etab, annee).await?;
        sqlx::query(
            "INSERT INTO ent_voeu_campagne (id, etablissement_id, annee_id, ouverte_du, ouverte_au, consigne, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id, annee_id) DO UPDATE
                SET ouverte_du = EXCLUDED.ouverte_du, ouverte_au = EXCLUDED.ouverte_au, consigne = EXCLUDED.consigne,
                    modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(b.ouverte_du)
        .bind(b.ouverte_au)
        .bind(&consigne)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            "voeux_campagne",
            "Campagne de vœux de service datée",
            json!({ "annee_id": annee, "du": b.ouverte_du, "au": b.ouverte_au }),
            actor,
        )
        .await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let c = campagnes_tx(&mut tx, etab, Some(annee))
            .await?
            .pop()
            .ok_or_else(introuvable)?
            .dto(jour);
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// PRS-127 : mes campagnes et ma réponse. Rien sur les autres.
    pub async fn mes_voeux_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<MesVoeuxDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some(agent) = agent_du_user_tx(&mut tx, etab, actor).await? else {
            return Ok(MesVoeuxDto {
                campagnes: Vec::new(),
                disciplines: Vec::new(),
                niveaux: Vec::new(),
                matieres: Vec::new(),
            });
        };
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let (niveaux, matieres) = niveaux_et_matieres_tx(&mut tx, etab).await?;
        let mut miens = voeux_tx(&mut tx, etab, None, Some(&[agent])).await?;
        let campagnes = campagnes_tx(&mut tx, etab, None)
            .await?
            .into_iter()
            .filter(|c| c.statut != "cloturee")
            .map(|c| {
                let mon_voeu = miens
                    .iter()
                    .position(|v| v.annee_id == c.annee_id)
                    .map(|i| miens.remove(i).dto(&niveaux, &matieres));
                MaCampagneDto {
                    campagne: c.dto(jour),
                    mon_voeu,
                }
            })
            // Fermée sans réponse : plus rien à y faire ni à y lire.
            .filter(|c| c.mon_voeu.is_some() || c.campagne.ouverte_au >= jour)
            .collect();
        let disciplines = disciplines_coordonnees_tx(&mut tx, etab, agent, jour).await?;
        Ok(MesVoeuxDto {
            campagnes,
            disciplines,
            niveaux,
            matieres,
        })
    }

    /// PRS-127 : dépose ou remplace mes vœux, tant que la campagne est ouverte.
    pub async fn deposer_voeux_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        annee: Uuid,
        b: &DeposerVoeuxBody,
    ) -> Result<VoeuDto, EntDbError> {
        nombre(b.heures_sup_acceptees, 20.0)?;
        let options = texte(
            b.options.as_deref(),
            500,
            "Les options dépassent 500 caractères.",
        )?;
        let commentaire = texte(
            b.commentaire.as_deref(),
            500,
            "Le commentaire dépasse 500 caractères.",
        )?;
        let sans_doublon = |ids: &[Uuid]| ids.iter().copied().collect::<HashSet<_>>();
        let (sn, sm) = (sans_doublon(&b.niveau_ids), sans_doublon(&b.matiere_ids));
        if sn.len() > 30 || sm.len() > 30 {
            return Err(invalide("Choisissez 30 niveaux et 30 matières au plus."));
        }
        if sn.is_empty()
            && sm.is_empty()
            && options.is_none()
            && commentaire.is_none()
            && b.heures_sup_acceptees.is_none()
        {
            return Err(invalide("Indiquez au moins un vœu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent = agent_du_user_tx(&mut tx, etab, actor)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let campagne = campagnes_tx(&mut tx, etab, Some(annee))
            .await?
            .pop()
            .ok_or_else(introuvable)?
            .dto(jour);
        if !campagne.ouverte {
            return Err(conflit("La campagne de vœux n'est pas ouverte."));
        }
        let (niveaux, matieres) = niveaux_et_matieres_tx(&mut tx, etab).await?;
        if !sn.iter().all(|i| niveaux.iter().any(|r| r.id == *i))
            || !sm.iter().all(|i| matieres.iter().any(|r| r.id == *i))
        {
            return Err(invalide("Niveau ou matière inconnu."));
        }
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_agent_voeu_service
               (id, etablissement_id, annee_id, agent_id, niveau_ids, matiere_ids, options, heures_sup_acceptees, commentaire)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8::float8::numeric(4,2),$9)
             ON CONFLICT (etablissement_id, annee_id, agent_id) DO UPDATE
                SET niveau_ids = EXCLUDED.niveau_ids, matiere_ids = EXCLUDED.matiere_ids, options = EXCLUDED.options,
                    heures_sup_acceptees = EXCLUDED.heures_sup_acceptees, commentaire = EXCLUDED.commentaire, depose_le = now()
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(agent)
        .bind(sn.into_iter().collect::<Vec<_>>())
        .bind(sm.into_iter().collect::<Vec<_>>())
        .bind(&options)
        .bind(b.heures_sup_acceptees)
        .bind(&commentaire)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        publier_service_tx(
            &mut tx,
            etab,
            types::SERVICE_VOEUX_DEPOSES,
            id,
            json!({ "annee_id": annee, "agent_id": agent }),
            actor,
        )
        .await?;
        let v = voeux_tx(&mut tx, etab, Some(annee), Some(&[agent]))
            .await?
            .pop()
            .ok_or_else(introuvable)?
            .dto(&niveaux, &matieres);
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PRS-127 : les vœux que l'appelant peut lire, et qui n'a pas répondu.
    pub async fn voeux_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<VoeuxDto, EntDbError> {
        let regard = self.regard_repartition(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_tx(&mut tx, etab, annee).await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let equipe = match &regard {
            Regard::Direction => enseignants_tx(&mut tx, etab, jour, None).await?,
            Regard::Coordinateur(_, codes) => {
                let m = matieres_des_disciplines_tx(&mut tx, etab, codes).await?;
                enseignants_tx(&mut tx, etab, jour, Some(&m)).await?
            }
        };
        let ids: Vec<Uuid> = equipe.iter().map(|a| a.id).collect();
        let borne = (regard != Regard::Direction).then_some(ids.as_slice());
        let (niveaux, matieres) = niveaux_et_matieres_tx(&mut tx, etab).await?;
        let voeux: Vec<VoeuDto> = voeux_tx(&mut tx, etab, Some(annee), borne)
            .await?
            .into_iter()
            .map(|v| v.dto(&niveaux, &matieres))
            .collect();
        let campagne = campagnes_tx(&mut tx, etab, Some(annee))
            .await?
            .pop()
            .map(|c| c.dto(jour));
        let sans_reponse = if campagne.is_some() {
            equipe
                .into_iter()
                .filter(|a| !voeux.iter().any(|v| v.agent_id == a.id))
                .collect()
        } else {
            Vec::new()
        };
        Ok(VoeuxDto {
            campagne,
            voeux,
            sans_reponse,
            peut_ouvrir: regard == Regard::Direction,
        })
    }
}

// ───────────────────────────── Scénarios et propositions ─────────────────────────────

#[derive(Clone, sqlx::FromRow)]
struct LigneScenario {
    id: Uuid,
    annee_id: Uuid,
    nom: String,
    note: Option<String>,
    discipline_code: Option<String>,
    propose_par_agent_id: Option<Uuid>,
    propose_par: Option<String>,
    etat: String,
    motif_arbitrage: Option<String>,
    services: i64,
    sans_titulaire: i64,
}

impl LigneScenario {
    /// Le brouillon d'un coordinateur reste le sien ; celui de la direction ne se montre pas aux équipes.
    fn visible(&self, r: &Regard) -> bool {
        match r {
            Regard::Direction => self.discipline_code.is_none() || self.etat != "brouillon",
            Regard::Coordinateur(_, codes) => self
                .discipline_code
                .as_ref()
                .is_some_and(|c| codes.contains(c)),
        }
    }

    fn modifiable(&self, r: &Regard) -> bool {
        match r {
            Regard::Direction => self.discipline_code.is_none() && self.etat == "brouillon",
            Regard::Coordinateur(..) => self.visible(r) && self.etat == "brouillon",
        }
    }

    fn dto(self, r: &Regard) -> ScenarioResumeDto {
        ScenarioResumeDto {
            modifiable: self.modifiable(r),
            id: self.id,
            annee_id: self.annee_id,
            nom: self.nom,
            note: self.note,
            discipline_code: self.discipline_code,
            propose_par: self.propose_par,
            etat: self.etat,
            motif_arbitrage: self.motif_arbitrage,
            services: self.services,
            sans_titulaire: self.sans_titulaire,
        }
    }
}

async fn scenarios_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<Uuid>,
    id: Option<Uuid>,
) -> Result<Vec<LigneScenario>, EntDbError> {
    sqlx::query_as(
        "SELECT x.id, x.annee_id, x.nom, x.note, x.discipline_code, x.propose_par_agent_id,
                CASE WHEN p.id IS NULL THEN NULL ELSE btrim(coalesce(p.prenom || ' ', '') || p.nom) END AS propose_par,
                x.etat, x.motif_arbitrage,
                (SELECT count(*) FROM ent_repartition_scenario_ligne l
                  WHERE l.etablissement_id = x.etablissement_id AND l.scenario_id = x.id) AS services,
                (SELECT count(*) FROM ent_repartition_scenario_ligne l
                  WHERE l.etablissement_id = x.etablissement_id AND l.scenario_id = x.id AND l.agent_id IS NULL) AS sans_titulaire
           FROM ent_repartition_scenario x
           LEFT JOIN ent_agent a ON a.etablissement_id = x.etablissement_id AND a.id = x.propose_par_agent_id
           LEFT JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE x.etablissement_id = $1 AND ($2::uuid IS NULL OR x.annee_id = $2) AND ($3::uuid IS NULL OR x.id = $3)
          ORDER BY (x.etat = 'retenu') DESC, x.discipline_code NULLS FIRST, x.cree_le DESC, x.id",
    )
    .bind(etab)
    .bind(annee)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Le scénario, verrouillé ; introuvable s'il n'est pas visible de l'appelant.
async fn scenario_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    r: &Regard,
) -> Result<LigneScenario, EntDbError> {
    sqlx::query(
        "SELECT 1 FROM ent_repartition_scenario WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    scenarios_tx(conn, etab, None, Some(id))
        .await?
        .pop()
        .filter(|s| s.visible(r))
        .ok_or_else(introuvable)
}

#[derive(sqlx::FromRow)]
struct TitulairePrevu {
    service_id: Uuid,
    intervention_id: Option<Uuid>,
    agent_id: Option<Uuid>,
    heures: Option<f64>,
}

/// Services `prevu` de l'année et leur titulaire actuel ; bornés à des matières si elles sont données.
async fn titulaires_prevus_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    matieres: Option<&[Uuid]>,
) -> Result<Vec<TitulairePrevu>, EntDbError> {
    sqlx::query_as(
        "SELECT s.id AS service_id, t.id AS intervention_id, t.agent_id, t.heures_hebdo::float8 AS heures
           FROM ent_service_enseignement s
           LEFT JOIN LATERAL (
                SELECT i.id, i.agent_id, i.heures_hebdo FROM ent_service_intervenant i
                 WHERE i.etablissement_id = s.etablissement_id AND i.service_id = s.id
                   AND i.nature = 'titulaire' AND i.annule_le IS NULL
                 ORDER BY i.du DESC LIMIT 1) t ON true
          WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.etat = 'prevu'
            AND ($3::uuid[] IS NULL OR s.matiere_id = ANY($3))
          ORDER BY s.id",
    )
    .bind(etab)
    .bind(annee)
    .bind(matieres)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn compte_agent_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    let r: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT p.user_id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(agent)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.and_then(|(u,)| u))
}

/// Prévient une fiche si elle a un compte. `cle` dédoublonne : la même clé ne prévient qu'une fois.
pub(crate) async fn prevenir_agent_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    source: Uuid,
    cle: String,
    titre: &str,
    corps: &str,
) -> Result<bool, EntDbError> {
    let Some(user) = compte_agent_tx(conn, etab, agent).await? else {
        return Ok(false);
    };
    prevenir_compte_tx(conn, etab, user, source, cle, titre, corps).await?;
    Ok(true)
}

async fn prevenir_compte_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    source: Uuid,
    cle: String,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    // Identifiant dérivé de la clé : l'avis à l'écran se dédoublonne comme l'envoi.
    let empreinte =
        crate::documents_signature::sha256_hex(format!("{etab}:{user}:{cle}").as_bytes());
    let avis = Uuid::parse_str(&empreinte[..32])
        .map_err(|_| EntDbError::Domain(domain_eleve::DomainError::Infrastructure))?;
    notifier_personne(
        conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind: KIND_REPARTITION,
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "systeme",
            source_id: source,
            cle_dedup: cle,
            droit_requis: None,
            regroupable: true,
            canaux_voulus: &["email", "push"],
        },
        avis,
        Utc::now(),
    )
    .await?;
    Ok(())
}

impl PgEnt {
    pub async fn scenarios_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<ScenariosDto, EntDbError> {
        let r = self.regard_repartition(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom = nom_annee_tx(&mut tx, etab, annee).await?;
        let scenarios = scenarios_tx(&mut tx, etab, Some(annee), None)
            .await?
            .into_iter()
            .filter(|s| s.visible(&r))
            .map(|s| s.dto(&r))
            .collect();
        Ok(ScenariosDto {
            annee: nom,
            scenarios,
            arbitre: r == Regard::Direction,
            mes_disciplines: match r {
                Regard::Direction => Vec::new(),
                Regard::Coordinateur(_, codes) => codes,
            },
        })
    }

    /// PRS-51, PRS-128 : nouveau brouillon, à partir de la répartition actuelle ou d'un autre scénario visible.
    pub async fn scenario_creer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
        b: &CreerScenarioBody,
    ) -> Result<Uuid, EntDbError> {
        let r = self.regard_repartition(etab, actor, role).await?;
        let nom = texte(Some(&b.nom), 80, "Le nom dépasse 80 caractères.")?
            .ok_or_else(|| invalide("Donnez un nom au scénario."))?;
        let note = texte(b.note.as_deref(), 1000, "La note dépasse 1 000 caractères.")?;
        let (discipline, auteur) = match (&r, b.discipline_code.as_deref()) {
            (Regard::Direction, None) => (None, None),
            (Regard::Direction, Some(_)) => {
                return Err(invalide(
                    "Une proposition de discipline vient de son coordinateur.",
                ))
            }
            (Regard::Coordinateur(agent, codes), Some(c)) if codes.iter().any(|x| x == c) => {
                (Some(c.to_string()), Some(*agent))
            }
            (Regard::Coordinateur(agent, codes), None) if codes.len() == 1 => {
                (codes.first().cloned(), Some(*agent))
            }
            (Regard::Coordinateur(..), None) => return Err(invalide("Précisez la discipline.")),
            (Regard::Coordinateur(..), Some(_)) => return Err(EntDbError::Forbidden),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_ouverte_tx(&mut tx, etab, annee).await?;
        if scenarios_tx(&mut tx, etab, Some(annee), None).await?.len() as i64 >= SCENARIOS_MAX {
            return Err(conflit(
                "Trop de scénarios pour cette année : supprimez des brouillons.",
            ));
        }
        let matieres = match &discipline {
            Some(c) => {
                Some(matieres_des_disciplines_tx(&mut tx, etab, std::slice::from_ref(c)).await?)
            }
            None => None,
        };
        let base = titulaires_prevus_tx(&mut tx, etab, annee, matieres.as_deref()).await?;
        if base.is_empty() {
            return Err(conflit(
                "Aucun service prévu à répartir : reconduisez d'abord la répartition.",
            ));
        }
        let copie: HashMap<Uuid, (Option<Uuid>, Option<f64>)> = match b.copie_de {
            Some(source) => {
                let s = scenario_tx(&mut tx, etab, source, &r).await?;
                if s.annee_id != annee {
                    return Err(invalide("Ce scénario concerne une autre année."));
                }
                sqlx::query_as::<_, (Uuid, Option<Uuid>, Option<f64>)>(
                    "SELECT service_id, agent_id, heures_hebdo::float8 FROM ent_repartition_scenario_ligne
                      WHERE etablissement_id = $1 AND scenario_id = $2",
                )
                .bind(etab)
                .bind(source)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .into_iter()
                .map(|(s, a, h)| (s, (a, h)))
                .collect()
            }
            None => HashMap::new(),
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_repartition_scenario
               (id, etablissement_id, annee_id, nom, note, discipline_code, propose_par_agent_id, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(annee)
        .bind(&nom)
        .bind(&note)
        .bind(&discipline)
        .bind(auteur)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (mut services, mut agents, mut heures) = (Vec::new(), Vec::new(), Vec::new());
        for l in &base {
            let (a, h) = copie
                .get(&l.service_id)
                .copied()
                .unwrap_or((l.agent_id, l.heures));
            services.push(l.service_id);
            agents.push(a);
            heures.push(h);
        }
        sqlx::query(
            "INSERT INTO ent_repartition_scenario_ligne (etablissement_id, scenario_id, service_id, agent_id, heures_hebdo)
             SELECT $1, $2, x.s, x.a, x.h::numeric(4,2)
               FROM unnest($3::uuid[], $4::uuid[], $5::float8[]) AS x(s, a, h)",
        )
        .bind(etab)
        .bind(id)
        .bind(&services)
        .bind(&agents)
        .bind(&heures)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn scenario_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ScenarioDto, EntDbError> {
        let r = self.regard_repartition(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = scenario_tx(&mut tx, etab, id, &r).await?;
        let annee = annee_tx(&mut tx, etab, s.annee_id).await?;
        #[derive(sqlx::FromRow)]
        struct L {
            service_id: Uuid,
            cible: String,
            matiere: String,
            heures_service: Option<f64>,
            agent_id: Option<Uuid>,
            agent: Option<String>,
            heures_hebdo: Option<f64>,
            actuel_id: Option<Uuid>,
            actuel: Option<String>,
        }
        let lignes: Vec<L> = sqlx::query_as(
            "SELECT l.service_id, coalesce(c.code, g.code, '') AS cible,
                    coalesce(nullif(v.matiere_libelle, ''), m.libelle, '') AS matiere,
                    v.heures_hebdo::float8 AS heures_service, l.agent_id,
                    CASE WHEN pa.id IS NULL THEN NULL ELSE btrim(coalesce(pa.prenom || ' ', '') || pa.nom) END AS agent,
                    l.heures_hebdo::float8 AS heures_hebdo, t.agent_id AS actuel_id,
                    CASE WHEN pt.id IS NULL THEN NULL ELSE btrim(coalesce(pt.prenom || ' ', '') || pt.nom) END AS actuel
               FROM ent_repartition_scenario_ligne l
               JOIN ent_service_enseignement v ON v.etablissement_id = l.etablissement_id AND v.id = l.service_id
               LEFT JOIN ent_classe c ON c.etablissement_id = v.etablissement_id AND c.id = v.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = v.etablissement_id AND g.id = v.groupe_id
               LEFT JOIN ent_matiere m ON m.etablissement_id = v.etablissement_id AND m.id = v.matiere_id
               LEFT JOIN ent_agent a ON a.etablissement_id = l.etablissement_id AND a.id = l.agent_id
               LEFT JOIN ent_personne pa ON pa.etablissement_id = a.etablissement_id AND pa.id = a.personne_id
               LEFT JOIN LATERAL (
                    SELECT i.agent_id FROM ent_service_intervenant i
                     WHERE i.etablissement_id = v.etablissement_id AND i.service_id = v.id
                       AND i.nature = 'titulaire' AND i.annule_le IS NULL ORDER BY i.du DESC LIMIT 1) t ON true
               LEFT JOIN ent_agent at ON at.etablissement_id = l.etablissement_id AND at.id = t.agent_id
               LEFT JOIN ent_personne pt ON pt.etablissement_id = at.etablissement_id AND pt.id = at.personne_id
              WHERE l.etablissement_id = $1 AND l.scenario_id = $2 AND v.etat <> 'annule'
              ORDER BY 3, 2, l.service_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Charge de chacun dans ce scénario. Pour une proposition, elle ne couvre que la discipline.
        let mut charges: BTreeMap<Uuid, (String, f64)> = BTreeMap::new();
        for l in &lignes {
            if let (Some(a), Some(nom)) = (l.agent_id, l.agent.as_ref()) {
                charges.entry(a).or_insert_with(|| (nom.clone(), 0.0)).1 +=
                    l.heures_hebdo.or(l.heures_service).unwrap_or(0.0);
            }
        }
        let ids: Vec<Uuid> = charges.keys().copied().collect();
        let dues: HashMap<Uuid, Option<f64>> = crate::personnels_prevision_service::heures_dues_tx(
            &mut tx,
            etab,
            s.annee_id,
            annee.date_debut,
            &ids,
        )
        .await?;
        let sup: HashMap<Uuid, Option<f64>> = voeux_tx(&mut tx, etab, Some(s.annee_id), Some(&ids))
            .await?
            .into_iter()
            .map(|v| (v.agent_id, v.heures_sup_acceptees))
            .collect();
        let mut charges: Vec<ChargeScenarioDto> = charges
            .into_iter()
            .map(|(agent_id, (agent, heures))| ChargeScenarioDto {
                agent_id,
                agent,
                heures,
                heures_dues: dues.get(&agent_id).copied().flatten(),
                heures_sup_acceptees: sup.get(&agent_id).copied().flatten(),
            })
            .collect();
        charges.sort_by_key(|a| a.agent.to_lowercase());
        let matieres = match &s.discipline_code {
            Some(c) => {
                Some(matieres_des_disciplines_tx(&mut tx, etab, std::slice::from_ref(c)).await?)
            }
            None => None,
        };
        let agents = enseignants_tx(&mut tx, etab, annee.date_debut, matieres.as_deref()).await?;
        Ok(ScenarioDto {
            resume: s.dto(&r),
            lignes: lignes
                .into_iter()
                .map(|l| LigneScenarioDto {
                    titulaire_actuel: if l.actuel_id == l.agent_id {
                        None
                    } else {
                        l.actuel
                    },
                    service_id: l.service_id,
                    cible: l.cible,
                    matiere: l.matiere,
                    heures_service: l.heures_service,
                    agent_id: l.agent_id,
                    agent: l.agent,
                    heures_hebdo: l.heures_hebdo,
                })
                .collect(),
            charges,
            agents,
        })
    }

    pub async fn scenario_modifier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ModifierScenarioBody,
    ) -> Result<(), EntDbError> {
        let r = self.regard_repartition(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = scenario_tx(&mut tx, etab, id, &r).await?;
        if !s.modifiable(&r) {
            return Err(conflit(
                "Ce scénario n'est plus un brouillon : copiez-le pour le reprendre.",
            ));
        }
        let annee = annee_ouverte_tx(&mut tx, etab, s.annee_id).await?;
        for l in &b.lignes {
            nombre(l.heures_hebdo, 40.0)?;
            if let Some(a) = l.agent_id {
                if !agent_disponible_tx(&mut tx, etab, a, annee.date_debut).await? {
                    return Err(conflit("Cette personne n'est pas en poste à la rentrée."));
                }
            }
            let n = sqlx::query(
                "UPDATE ent_repartition_scenario_ligne SET agent_id = $4, heures_hebdo = $5::float8::numeric(4,2)
                  WHERE etablissement_id = $1 AND scenario_id = $2 AND service_id = $3",
            )
            .bind(etab)
            .bind(id)
            .bind(l.service_id)
            .bind(l.agent_id)
            .bind(l.agent_id.and(l.heures_hebdo))
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?
            .rows_affected();
            if n == 0 {
                return Err(introuvable());
            }
        }
        sqlx::query("UPDATE ent_repartition_scenario SET modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        tx.commit().await.map_err(db)
    }

    /// Un brouillon se supprime ; ce qui a été proposé ou arbitré reste.
    pub async fn scenario_supprimer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let r = self.regard_repartition(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !scenario_tx(&mut tx, etab, id, &r).await?.modifiable(&r) {
            return Err(conflit("Seul un brouillon se supprime."));
        }
        sqlx::query("DELETE FROM ent_repartition_scenario WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        tx.commit().await.map_err(db)
    }

    /// PRS-128 : le coordinateur envoie sa proposition ; elle ne se modifie plus.
    pub async fn scenario_proposer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let r = self.regard_repartition(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = scenario_tx(&mut tx, etab, id, &r).await?;
        if s.discipline_code.is_none() {
            return Err(conflit("La direction retient directement ses scénarios."));
        }
        if !s.modifiable(&r) {
            return Err(conflit("Cette proposition a déjà été envoyée."));
        }
        annee_ouverte_tx(&mut tx, etab, s.annee_id).await?;
        sqlx::query("UPDATE ent_repartition_scenario SET etat = 'propose', modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        publier_service_tx(
            &mut tx,
            etab,
            types::SERVICE_REPARTITION_PROPOSEE,
            id,
            json!({ "scenario_id": id, "annee_id": s.annee_id, "discipline_code": s.discipline_code, "services": s.services }),
            actor,
        )
        .await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        for u in comptes_avec_action(self, &mut tx, etab, jour, Action::ServicesVoeux).await? {
            if u != actor {
                prevenir_compte_tx(
                    &mut tx,
                    etab,
                    u,
                    id,
                    format!("repartition:proposee:{id}"),
                    "Une proposition de répartition est à arbitrer",
                    "Un coordinateur de discipline vous propose sa répartition des services de l'année à venir.",
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)
    }

    /// PRS-51, PRS-128 : la direction retient (la répartition prévue suit) ou écarte. Un seul retenu par année et discipline.
    pub async fn scenario_arbitrer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ArbitrerScenarioBody,
    ) -> Result<ArbitrageDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesVoeux)
            .await?;
        let motif = texte(b.motif.as_deref(), 500, "Le motif dépasse 500 caractères.")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = scenario_tx(&mut tx, etab, id, &Regard::Direction).await?;
        let attendu = if s.discipline_code.is_some() {
            "propose"
        } else {
            "brouillon"
        };
        if s.etat != attendu {
            return Err(conflit("Ce scénario est déjà arbitré."));
        }
        if !b.retenir && s.discipline_code.is_some() && motif.is_none() {
            return Err(invalide(
                "Dites au coordinateur pourquoi sa proposition est écartée.",
            ));
        }
        let annee = annee_ouverte_tx(&mut tx, etab, s.annee_id).await?;
        let mut out = ArbitrageDto {
            etat: if b.retenir { "retenu" } else { "ecarte" }.into(),
            ..Default::default()
        };
        if b.retenir {
            sqlx::query(
                "UPDATE ent_repartition_scenario SET etat = 'ecarte', motif_arbitrage = 'Remplacé par un autre scénario',
                        arbitre_le = now(), arbitre_par_user_id = $4, modifie_le = now()
                  WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'retenu' AND discipline_code IS NOT DISTINCT FROM $3",
            )
            .bind(etab)
            .bind(s.annee_id)
            .bind(&s.discipline_code)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        }
        sqlx::query(
            "UPDATE ent_repartition_scenario SET etat = $3, motif_arbitrage = $4, arbitre_le = now(), arbitre_par_user_id = $5,
                    modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&out.etat)
        .bind(&motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if b.retenir {
            self.appliquer_scenario_tx(&mut tx, etab, actor, &s, annee.date_debut, &mut out)
                .await?;
        }
        journal_tx(
            &mut tx,
            etab,
            "repartition_arbitree",
            if b.retenir {
                "Scénario de répartition retenu"
            } else {
                "Scénario de répartition écarté"
            },
            json!({ "scenario_id": id, "annee_id": s.annee_id, "discipline_code": s.discipline_code,
                    "poses": out.titulaires_poses, "retires": out.titulaires_retires }),
            actor,
        )
        .await?;
        if let Some(agent) = s.propose_par_agent_id {
            let titre = if b.retenir {
                "Votre proposition de répartition est retenue"
            } else {
                "Votre proposition de répartition n'est pas retenue"
            };
            prevenir_agent_tx(
                &mut tx,
                etab,
                agent,
                id,
                format!("repartition:arbitree:{id}"),
                titre,
                "Retrouvez la réponse de la direction dans la préparation de la répartition.",
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    async fn appliquer_scenario_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        s: &LigneScenario,
        rentree: NaiveDate,
        out: &mut ArbitrageDto,
    ) -> Result<(), EntDbError> {
        let lignes: HashMap<Uuid, (Option<Uuid>, Option<f64>)> = sqlx::query_as::<
            _,
            (Uuid, Option<Uuid>, Option<f64>),
        >(
            "SELECT service_id, agent_id, heures_hebdo::float8 FROM ent_repartition_scenario_ligne
              WHERE etablissement_id = $1 AND scenario_id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(s, a, h)| (s, (a, h)))
        .collect();
        for a in lignes.values().filter_map(|l| l.0).collect::<HashSet<_>>() {
            if !agent_disponible_tx(conn, etab, a, rentree).await? {
                return Err(conflit("Un enseignant de ce scénario n'est plus en poste à la rentrée : corrigez une copie."));
            }
        }
        // Un service ouvert ou annulé depuis n'est plus touché : seule la répartition prévue suit le scénario.
        for t in titulaires_prevus_tx(conn, etab, s.annee_id, None).await? {
            let Some((agent, heures)) = lignes.get(&t.service_id).copied() else {
                continue;
            };
            if agent == t.agent_id && (agent.is_none() || heures == t.heures) {
                out.inchanges += 1;
                continue;
            }
            if let Some(iid) = t.intervention_id {
                sqlx::query(
                    "UPDATE ent_service_intervenant SET annule_le = now(), annule_motif = 'autre', annule_par_user_id = $3
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(iid)
                .bind(actor)
                .execute(&mut *conn)
                .await
                .map_err(ecriture)?;
                out.titulaires_retires += 1;
            }
            if let Some(a) = agent {
                inserer_intervention_tx(
                    conn,
                    etab,
                    actor,
                    t.service_id,
                    a,
                    "titulaire",
                    rentree,
                    None,
                    heures,
                    None,
                    "saisie",
                    Some(s.id),
                    t.intervention_id,
                )
                .await?;
                out.titulaires_poses += 1;
            }
            publier_service_tx(
                conn,
                etab,
                types::SERVICE_INTERVENANT_AJOUTE,
                t.service_id,
                json!({ "service_id": t.service_id, "agent_id": agent, "nature": "titulaire", "du": rentree, "scenario_id": s.id }),
                actor,
            )
            .await?;
        }
        Ok(())
    }
}

// ───────────────────────────── Publication prévisionnelle ─────────────────────────────

#[derive(Clone, Debug, PartialEq, sqlx::FromRow)]
struct CoursPrevu {
    agent_id: Uuid,
    service_id: Uuid,
    libelle: String,
    heures: Option<f64>,
}

/// Cours `prevu` d'une année par enseignant. Aucun élève.
async fn cours_prevus_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    agent: Option<Uuid>,
    service: Option<Uuid>,
) -> Result<Vec<CoursPrevu>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT ON (i.agent_id, s.id) i.agent_id, s.id AS service_id,
                left(concat_ws(' : ', coalesce(c.code, g.code), coalesce(nullif(s.matiere_libelle, ''), m.libelle)), 300) AS libelle,
                coalesce(i.heures_hebdo, s.heures_hebdo)::float8 AS heures
           FROM ent_service_enseignement s
           JOIN ent_service_intervenant i ON i.etablissement_id = s.etablissement_id AND i.service_id = s.id AND i.annule_le IS NULL
           LEFT JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
           LEFT JOIN ent_groupe g ON g.etablissement_id = s.etablissement_id AND g.id = s.groupe_id
           LEFT JOIN ent_matiere m ON m.etablissement_id = s.etablissement_id AND m.id = s.matiere_id
          WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.etat = 'prevu'
            AND i.nature IN ('titulaire', 'co_enseignant', 'intervenant', 'assistant')
            AND ($3::uuid IS NULL OR i.agent_id = $3) AND ($4::uuid IS NULL OR s.id = $4)
          ORDER BY i.agent_id, s.id, i.du DESC",
    )
    .bind(etab)
    .bind(annee)
    .bind(agent)
    .bind(service)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn cours_annonces_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    agent: Option<Uuid>,
    service: Option<Uuid>,
) -> Result<Vec<CoursPrevu>, EntDbError> {
    sqlx::query_as(
        "SELECT agent_id, service_id, libelle, heures_hebdo::float8 AS heures FROM ent_annee_repartition_annonce
          WHERE etablissement_id = $1 AND annee_id = $2 AND ($3::uuid IS NULL OR agent_id = $3) AND ($4::uuid IS NULL OR service_id = $4)
          ORDER BY libelle, service_id",
    )
    .bind(etab)
    .bind(annee)
    .bind(agent)
    .bind(service)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Pure : ce qui a changé pour une personne entre l'annonce et aujourd'hui.
fn comparer(annonces: &[CoursPrevu], prevus: &[CoursPrevu]) -> Vec<CoursPrevuDto> {
    let mut out: Vec<CoursPrevuDto> = prevus
        .iter()
        .map(|p| CoursPrevuDto {
            service_id: p.service_id,
            libelle: p.libelle.clone(),
            heures_hebdo: p.heures,
            changement: match annonces.iter().find(|a| a.service_id == p.service_id) {
                None => "ajoute",
                Some(a) if a.heures != p.heures || a.libelle != p.libelle => "modifie",
                Some(_) => "inchange",
            }
            .into(),
        })
        .collect();
    out.extend(
        annonces
            .iter()
            .filter(|a| !prevus.iter().any(|p| p.service_id == a.service_id))
            .map(|a| CoursPrevuDto {
                service_id: a.service_id,
                libelle: a.libelle.clone(),
                heures_hebdo: a.heures,
                changement: "retire".into(),
            }),
    );
    out.sort_by(|a, b| {
        a.libelle
            .cmp(&b.libelle)
            .then(a.service_id.cmp(&b.service_id))
    });
    out
}

/// R-P17 : un service d'une répartition déjà publiée a changé ; les intéressés sont prévenus, une fois par jour au plus.
/// Appelé après chaque écriture sur un service (`publier_service_tx`) ; sans effet hors d'une année publiée.
pub(crate) async fn signaler_changement_prevision_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    service: Uuid,
) -> Result<(), EntDbError> {
    let annee: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.annee_id FROM ent_service_enseignement s
           JOIN ent_annee_repartition_publication p ON p.etablissement_id = s.etablissement_id AND p.annee_id = s.annee_id
           JOIN ent_annee_scolaire y ON y.etablissement_id = s.etablissement_id AND y.id = s.annee_id AND y.statut = 'preparation'
          WHERE s.etablissement_id = $1 AND s.id = $2 AND s.etat IN ('prevu', 'annule')",
    )
    .bind(etab)
    .bind(service)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(annee) = annee else { return Ok(()) };
    let annonces = cours_annonces_tx(conn, etab, annee, None, Some(service)).await?;
    let prevus = cours_prevus_tx(conn, etab, annee, None, Some(service)).await?;
    let agents: HashSet<Uuid> = annonces.iter().chain(&prevus).map(|c| c.agent_id).collect();
    let jour = aujourdhui_tx(conn, etab).await?;
    for agent in agents {
        let de = |l: &[CoursPrevu]| {
            l.iter()
                .filter(|c| c.agent_id == agent)
                .cloned()
                .collect::<Vec<_>>()
        };
        if comparer(&de(&annonces), &de(&prevus))
            .iter()
            .any(|c| c.changement != "inchange")
        {
            prevenir_agent_tx(
                conn,
                etab,
                agent,
                annee,
                format!("repartition:changee:{annee}:{jour}"),
                "Votre service prévisionnel a changé",
                "La répartition de l'année à venir a été modifiée pour vous depuis sa publication.",
            )
            .await?;
        }
    }
    Ok(())
}

impl PgEnt {
    pub async fn publication_prevision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<PublicationPrevisionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesVoeux)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_tx(&mut tx, etab, annee).await?;
        let publiee_le: Option<DateTime<Utc>> =
            sqlx::query_scalar("SELECT publiee_le FROM ent_annee_repartition_publication WHERE etablissement_id = $1 AND annee_id = $2")
                .bind(etab)
                .bind(annee)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let agents: HashSet<Uuid> = cours_prevus_tx(&mut tx, etab, annee, None, None)
            .await?
            .into_iter()
            .map(|c| c.agent_id)
            .collect();
        Ok(PublicationPrevisionDto {
            annee_id: annee,
            publiee_le,
            enseignants: agents.len() as i64,
        })
    }

    /// PRS-129 : publie (ou republie) la répartition prévisionnelle et prévient chacun de ceux que cela concerne.
    pub async fn publier_prevision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<PublicationPrevisionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesVoeux)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if annee_ouverte_tx(&mut tx, etab, annee).await?.statut != "preparation" {
            return Err(conflit(
                "L'année est commencée : ouvrez les services plutôt que de publier une prévision.",
            ));
        }
        let prevus = cours_prevus_tx(&mut tx, etab, annee, None, None).await?;
        if prevus.is_empty() {
            return Err(conflit(
                "Aucun enseignant n'a de cours prévu : retenez d'abord une répartition.",
            ));
        }
        let publiee_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO ent_annee_repartition_publication (etablissement_id, annee_id, publiee_par_user_id) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id, annee_id) DO UPDATE SET publiee_le = now(), publiee_par_user_id = EXCLUDED.publiee_par_user_id
             RETURNING publiee_le",
        )
        .bind(etab)
        .bind(annee)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let avant = cours_annonces_tx(&mut tx, etab, annee, None, None).await?;
        sqlx::query("DELETE FROM ent_annee_repartition_annonce WHERE etablissement_id = $1 AND annee_id = $2")
            .bind(etab)
            .bind(annee)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        for c in &prevus {
            sqlx::query(
                "INSERT INTO ent_annee_repartition_annonce (etablissement_id, annee_id, agent_id, service_id, libelle, heures_hebdo)
                 VALUES ($1,$2,$3,$4,$5,$6::float8::numeric(4,2))",
            )
            .bind(etab)
            .bind(annee)
            .bind(c.agent_id)
            .bind(c.service_id)
            .bind(&c.libelle)
            .bind(c.heures)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        }
        let agents: HashSet<Uuid> = prevus.iter().chain(&avant).map(|c| c.agent_id).collect();
        for a in &agents {
            prevenir_agent_tx(
                &mut tx,
                etab,
                *a,
                annee,
                format!("repartition:publiee:{annee}:{}", publiee_le.timestamp()),
                "Votre service prévisionnel est publié",
                "La direction a publié vos cours de l'année à venir. Ils sont prévisionnels et peuvent encore changer.",
            )
            .await?;
        }
        let faits = json!({ "annee_id": annee, "enseignants": agents.len() });
        journal_tx(
            &mut tx,
            etab,
            "repartition_publiee",
            "Répartition prévisionnelle publiée",
            faits.clone(),
            actor,
        )
        .await?;
        publier_service_tx(
            &mut tx,
            etab,
            types::SERVICE_REPARTITION_PUBLIEE,
            annee,
            faits,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PublicationPrevisionDto {
            annee_id: annee,
            publiee_le: Some(publiee_le),
            enseignants: agents.len() as i64,
        })
    }

    /// PRS-129 : mes cours des années publiées, avec ce qui a changé depuis.
    pub async fn ma_prevision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<MaPrevisionDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some(agent) = agent_du_user_tx(&mut tx, etab, actor).await? else {
            return Ok(Vec::new());
        };
        let annees: Vec<(Uuid, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT y.id, y.libelle, p.publiee_le FROM ent_annee_repartition_publication p
               JOIN ent_annee_scolaire y ON y.etablissement_id = p.etablissement_id AND y.id = p.annee_id
              WHERE p.etablissement_id = $1 AND y.statut = 'preparation' ORDER BY y.date_debut",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (annee_id, annee, publiee_le) in annees {
            let annonces = cours_annonces_tx(&mut tx, etab, annee_id, Some(agent), None).await?;
            let prevus = cours_prevus_tx(&mut tx, etab, annee_id, Some(agent), None).await?;
            if annonces.is_empty() && prevus.is_empty() {
                continue;
            }
            let heures = prevus.iter().filter_map(|c| c.heures).sum();
            out.push(MaPrevisionDto {
                annee_id,
                annee,
                publiee_le,
                cours: comparer(&annonces, &prevus),
                heures,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(service: u128, libelle: &str, heures: f64) -> CoursPrevu {
        CoursPrevu {
            agent_id: Uuid::nil(),
            service_id: Uuid::from_u128(service),
            libelle: libelle.into(),
            heures: Some(heures),
        }
    }

    #[test]
    fn la_comparaison_dit_ce_qui_a_change_depuis_la_publication() {
        let annonces = [
            c(1, "4A : Maths", 3.5),
            c(2, "5B : Maths", 3.5),
            c(3, "6C : Maths", 4.5),
        ];
        let prevus = [
            c(1, "4A : Maths", 3.5),
            c(2, "5B : Maths", 4.0),
            c(4, "3D : Maths", 3.5),
        ];
        let l: Vec<(String, String)> = comparer(&annonces, &prevus)
            .into_iter()
            .map(|x| (x.libelle, x.changement))
            .collect();
        let attendu = [
            ("3D : Maths", "ajoute"),
            ("4A : Maths", "inchange"),
            ("5B : Maths", "modifie"),
            ("6C : Maths", "retire"),
        ];
        assert_eq!(l, attendu.map(|(a, b)| (a.to_string(), b.to_string())));
        assert!(comparer(&[], &[]).is_empty());
    }

    #[test]
    fn chacun_ne_voit_que_les_scenarios_qui_le_concernent() {
        let s = |discipline: Option<&str>, etat: &str| LigneScenario {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            nom: "A".into(),
            note: None,
            discipline_code: discipline.map(str::to_string),
            propose_par_agent_id: None,
            propose_par: None,
            etat: etat.into(),
            motif_arbitrage: None,
            services: 1,
            sans_titulaire: 0,
        };
        let d = Regard::Direction;
        let maths = Regard::Coordinateur(Uuid::nil(), vec!["maths".into()]);
        assert!(s(None, "brouillon").visible(&d) && s(None, "brouillon").modifiable(&d));
        assert!(
            !s(None, "brouillon").visible(&maths),
            "les hypothèses de la direction restent à la direction"
        );
        assert!(
            !s(Some("maths"), "brouillon").visible(&d),
            "un brouillon de coordinateur n'est pas encore envoyé"
        );
        assert!(
            s(Some("maths"), "propose").visible(&d) && !s(Some("maths"), "propose").modifiable(&d)
        );
        assert!(
            s(Some("maths"), "brouillon").modifiable(&maths)
                && !s(Some("maths"), "propose").modifiable(&maths)
        );
        assert!(!s(Some("svt"), "propose").visible(&maths));
    }
}
