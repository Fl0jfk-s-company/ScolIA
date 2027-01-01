//! Socle 12, lot AS8 : **dispenses de présence** et **demandes de dispense** (`docs/socles/12_ASSIDUITE.md` §12, §17.7,
//! §22.5 ; RA-27, R-AS4, DA-16). Migration 2294.
//!
//! - **Dispense de présence ≠ inaptitude** : l'inaptitude (certificat médical) est au socle 34 et l'élève inapte reste
//!   **attendu** ; la dispense de présence est une **décision de l'établissement** (vie scolaire, direction) posée pour une
//!   matière, un cours ou une séance, sur des dates qui ne dépassent pas l'année scolaire. Aucune donnée médicale ici : un
//!   libellé neutre de 80 caractères au plus, rappelé à l'écran.
//! - **Sans présence requise** : à l'appel l'élève est « attendu ailleurs (dispensé) », **jamais compté absent**. **Avec
//!   présence requise** : il est proposé « présent, dispensé de pratique » ; s'il manque, c'est une absence ordinaire.
//! - **La famille et l'élève majeur demandent, ils ne posent pas** (DA-16) : la demande (matière ou cours, dates, libellé)
//!   attend la décision de la vie scolaire, qui fixe aussi la présence requise. Une décision positive pose la dispense.
//! - **Dispense ponctuelle** (AS-162) : le professeur qui a la main sur l'appel peut dispenser un élève de **sa séance**.
//! - **Historique** : pose, raccourcissement, clôture et annulation sont tracés (`ent_asd_dispense_version`).
//! - **Pré-remplissage** : [`PgEnt::dispenses_applicables_tx`] est lu par le pré-remplissage de l'appel (AS2) ; une dispense
//!   posée ou terminée rafraîchit les appels ouverts du jour.
//! - **Limites** : le droit propre `dispenses.gerer` n'existe pas encore au catalogue d'actions (on réutilise `appel.corriger`,
//!   cercle vie scolaire et direction) ; l'alerte d'inaptitude de plus de trois mois et le reflet du socle 34 attendent le
//!   lot S2 de la santé ; la portée « activité » (natation) se pose pour l'instant comme un cours ou une matière.

use ent_db_noyau::creneaux_courants;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::assiduite_as11::bornes_annee;
use crate::assiduite_as2::SituationAsd;
use crate::assiduite_as3::REFUS_DEMANDE;
use crate::assiduite_as7::annee_scolaire_du;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use ent_auth::Action;

/// Portées d'une dispense.
pub const PORTEES: [&str; 3] = ["matiere", "cours", "seance"];

/// Nature « technique » d'une dispense **avec** présence requise : l'appel propose « présent, dispensé de pratique ».
pub const NATURE_DISPENSE_PRATIQUE: &str = "dispense_pratique";

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

/// Inaptitudes d'EPS en cours (infirmerie, socle 34) des élèves, pour un cours d'EPS seulement : lues comme des
/// dispenses avec présence requise. Ni motif, ni incapacités, ni nature ne sortent d'ici (EQ036).
pub(crate) async fn inaptitudes_eps_tx(
    tx: &mut PgConnection,
    etab: Uuid,
    creneau_id: Option<Uuid>,
    jour: NaiveDate,
    eleves: &[Uuid],
) -> Result<Vec<SituationAsd>, EntDbError> {
    let Some(creneau_id) = creneau_id else { return Ok(Vec::new()) };
    let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT DISTINCT ON (i.eleve_id) i.id, i.eleve_id
           FROM ent_san_inaptitude i
          WHERE i.etablissement_id = $1 AND i.eleve_id = ANY($3) AND i.matiere = 'eps'
            AND i.du <= $2 AND i.au >= $2 AND (i.levee_le IS NULL OR i.levee_le > $2)
            AND EXISTS (SELECT 1 FROM ent_edt_creneau c
                          LEFT JOIN ent_matiere m ON m.etablissement_id = c.etablissement_id AND m.id = c.matiere_id
                         WHERE c.etablissement_id = $1 AND c.id = $4
                           AND (upper(COALESCE(m.code, '')) = 'EPS'
                                OR lower(btrim(c.matiere_libelle)) LIKE 'eps%'
                                OR lower(btrim(COALESCE(m.libelle, c.matiere_libelle))) LIKE 'éducation physique%'))
          ORDER BY i.eleve_id, i.du DESC",
    )
    .bind(etab)
    .bind(jour)
    .bind(eleves)
    .bind(creneau_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(id, eleve_id)| SituationAsd {
            id,
            eleve_id,
            nature: NATURE_DISPENSE_PRATIQUE.to_string(),
            debut_jour: jour,
            debut_heure: None,
            fin_jour: jour,
            fin_heure: None,
            heure_arrivee_prevue: None,
            source: "socle".to_string(),
            lieu_code: None,
            etat: "active".to_string(),
        })
        .collect())
}

/// Libellé neutre : contrôles réduits à des espaces, bornes en caractères ; vide → absent.
pub fn intitule_net(s: Option<&str>) -> Result<Option<String>, EntDbError> {
    let Some(s) = s else { return Ok(None) };
    let n: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string();
    if n.is_empty() {
        return Ok(None);
    }
    if n.chars().count() > 80 {
        return Err(invalide(
            "libellé trop long (80 caractères au plus, sans information de santé)",
        ));
    }
    Ok(Some(n))
}

/// Une période de dispense est-elle valable ? À venir ou en cours, dans l'année scolaire du début.
pub fn periode_valable(
    debut: NaiveDate,
    fin: NaiveDate,
    aujourdhui: NaiveDate,
) -> Result<(), EntDbError> {
    if fin < debut {
        return Err(invalide("la fin précède le début"));
    }
    if debut < aujourdhui {
        return Err(invalide(
            "une dispense n'est jamais rétroactive : elle commence aujourd'hui ou plus tard",
        ));
    }
    let (_, fin_annee) =
        bornes_annee(&annee_scolaire_du(debut)).ok_or(invalide("année scolaire invalide"))?;
    if fin > fin_annee {
        return Err(invalide("une dispense ne dépasse pas l'année scolaire"));
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoserDispense {
    pub eleve_id: Uuid,
    pub portee: String,
    pub matiere_id: Option<Uuid>,
    pub cours_id: Option<Uuid>,
    pub seance_id: Option<Uuid>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub presence_requise: bool,
    pub intitule: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TerminerDispense {
    /// Premier jour **sans** dispense ; absent : aujourd'hui.
    pub a_partir_du: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemandeDispense {
    pub eleve_id: Uuid,
    pub portee: String,
    pub matiere_id: Option<Uuid>,
    pub cours_id: Option<Uuid>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub intitule: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionDispense {
    /// `accordee` ou `refusee`.
    pub decision: String,
    /// Obligatoire pour une dispense accordée.
    pub presence_requise: Option<bool>,
    /// Obligatoire pour un refus (`refusee_*`).
    pub decision_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DispenseVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: Option<String>,
    pub portee: String,
    pub cible: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub presence_requise: bool,
    pub intitule: Option<String>,
    pub origine: String,
    pub etat: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DemandeDispenseVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: Option<String>,
    pub portee: Option<String>,
    pub cible: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub intitule: Option<String>,
    pub etat: String,
    pub decision_code: Option<String>,
    pub dispense_id: Option<Uuid>,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

/// Ce qu'on peut dispenser pour un élève : une matière ou un cours de sa classe.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CibleDispense {
    /// `matiere` ou `cours`.
    pub portee: String,
    pub id: Uuid,
    pub libelle: String,
}

const JOURS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

// Une même matière porte des libellés différents selon la classe : on prend celui de la classe de l'élève (`e`).
const CIBLE_DISPENSE: &str = "CASE d.portee
    WHEN 'matiere' THEN (SELECT c.matiere_libelle FROM ent_edt_creneau c
                          WHERE c.etablissement_id = d.etablissement_id AND c.matiere_id = d.matiere_id
                          ORDER BY (c.classe = e.classe) DESC, c.matiere_libelle LIMIT 1)
    WHEN 'cours' THEN (SELECT c.matiere_libelle || ' · ' || c.classe FROM ent_edt_creneau c
                        WHERE c.etablissement_id = d.etablissement_id AND c.id = d.cours_id)
    ELSE (SELECT 'Séance du ' || to_char(a.jour, 'DD/MM/YYYY') || COALESCE(' · ' || a.matiere_libelle, '')
            FROM ent_appel a WHERE a.etablissement_id = d.etablissement_id AND a.id = d.seance_id) END";

const COLONNES_DISPENSE: &str =
    "d.id, d.eleve_id, trim(e.prenom || ' ' || e.nom) AS eleve_nom, d.portee, ";

fn sql_dispenses(filtre: &str) -> String {
    format!(
        "SELECT {COLONNES_DISPENSE}{CIBLE_DISPENSE} AS cible, d.debut, d.fin, d.presence_requise, d.intitule, d.origine, d.etat, d.cree_le
           FROM ent_asd_dispense d
           JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
          WHERE d.etablissement_id = $1 {filtre}
          ORDER BY (d.etat = 'active') DESC, d.debut DESC, d.id LIMIT 300"
    )
}

fn sql_demandes(filtre: &str) -> String {
    format!(
        "SELECT m.id, m.eleve_id, trim(e.prenom || ' ' || e.nom) AS eleve_nom, m.portee,
                CASE m.portee
                  WHEN 'matiere' THEN (SELECT c.matiere_libelle FROM ent_edt_creneau c
                                        WHERE c.etablissement_id = m.etablissement_id AND c.matiere_id = m.matiere_id
                                        ORDER BY (c.classe = e.classe) DESC, c.matiere_libelle LIMIT 1)
                  ELSE (SELECT c.matiere_libelle || ' · ' || c.classe FROM ent_edt_creneau c
                         WHERE c.etablissement_id = m.etablissement_id AND c.id = m.cours_id) END AS cible,
                m.jour_debut AS debut, m.jour_fin AS fin, m.intitule, m.etat, m.decision_code, m.dispense_id, m.cree_le
           FROM ent_asd_demande m
           JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id AND e.id = m.eleve_id
          WHERE m.etablissement_id = $1 AND m.type = 'dispense' {filtre}
          ORDER BY (m.etat = 'en_attente') DESC, m.cree_le DESC, m.id LIMIT 300"
    )
}

impl PgEnt {
    /// Dispenses qui s'appliquent à l'appel (`appel_id`, `jour`, séance `creneau_id`) pour ces élèves, rendues comme des
    /// **situations** (même forme que celles d'AS2) : l'identifiant est celui de la dispense, la nature `dispense_presence`
    /// (sans présence requise) ou `dispense_pratique` (avec). Lu par le pré-remplissage, dans sa transaction.
    pub(crate) async fn dispenses_applicables_tx(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        appel_id: Uuid,
        creneau_id: Option<Uuid>,
        jour: NaiveDate,
        eleves: &[Uuid],
    ) -> Result<Vec<SituationAsd>, EntDbError> {
        let rows = sqlx::query(
            "SELECT d.id, d.eleve_id, d.presence_requise
               FROM ent_asd_dispense d
              WHERE d.etablissement_id = $1 AND d.etat = 'active' AND d.debut <= $2 AND d.fin >= $2
                AND d.eleve_id = ANY($3)
                AND ( (d.portee = 'seance' AND d.seance_id = $4)
                   OR (d.portee = 'cours' AND d.cours_id = $5)
                   OR (d.portee = 'matiere' AND d.matiere_id IS NOT NULL AND d.matiere_id = (
                         SELECT c.matiere_id FROM ent_edt_creneau c WHERE c.etablissement_id = $1 AND c.id = $5)) )",
        )
        .bind(etab)
        .bind(jour)
        .bind(eleves)
        .bind(appel_id)
        .bind(creneau_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let requise: bool = r.get("presence_requise");
                SituationAsd {
                    id: r.get("id"),
                    eleve_id: r.get("eleve_id"),
                    nature: if requise {
                        NATURE_DISPENSE_PRATIQUE
                    } else {
                        "dispense_presence"
                    }
                    .to_string(),
                    debut_jour: jour,
                    debut_heure: None,
                    fin_jour: jour,
                    fin_heure: None,
                    heure_arrivee_prevue: None,
                    source: "vie_scolaire".to_string(),
                    lieu_code: None,
                    etat: "active".to_string(),
                }
            })
            .collect())
    }

    async fn cible_dispense_existe(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        portee: &str,
        matiere: Option<Uuid>,
        cours: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let ok: bool = match (portee, matiere, cours) {
            ("matiere", Some(m), None) => sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_edt_creneau WHERE etablissement_id = $1 AND matiere_id = $2)")
                .bind(etab)
                .bind(m)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?,
            ("cours", None, Some(c)) => sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_edt_creneau WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(c)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?,
            _ => return Err(invalide("portée incohérente : une matière ou un cours, pas les deux")),
        };
        if ok {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    async fn eleve_existe_as8(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    /// Matières et cours de la classe d'un élève, à proposer pour une dispense ou une demande : la vie scolaire et la
    /// direction, ou la famille et l'élève pour leur enfant. Aucun nom de professeur.
    /// Réponse habituelle de l'établissement à « l'élève reste-t-il en cours ? » : à partir de combien de jours
    /// une dispense propose « dispensé de venir » (0 : jamais). Une proposition, que la personne change.
    pub async fn dispense_habitude_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<i64, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::AppelCorriger)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(crate::structure_etab::structure::parametre(
            &mut tx,
            etab,
            "dispense.dispense_de_venir_a_partir_de_jours",
        )
        .await?
        .as_i64()
        .unwrap_or(0))
    }

    pub async fn dispense_cibles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<CibleDispense>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::AppelCorriger)
            .await?
            && self
                .qualite_famille(etab, acteur, role, eleve, true)
                .await?
                .is_none()
        {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            concat!("SELECT c.id, c.matiere_id, c.matiere_libelle, c.jour_semaine, c.heure_debut, c.heure_fin
               FROM ", creneaux_courants!(), " c
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.classe = c.classe
              WHERE e.etablissement_id = $1 AND e.id = $2
              ORDER BY c.matiere_libelle, c.jour_semaine, c.heure_debut, c.id"),
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut vues: Vec<CibleDispense> = Vec::new();
        let mut matieres: Vec<Uuid> = Vec::new();
        for r in &rows {
            let (libelle, matiere): (String, Option<Uuid>) =
                (r.get("matiere_libelle"), r.get("matiere_id"));
            if let Some(m) = matiere.filter(|m| !matieres.contains(m)) {
                matieres.push(m);
                vues.push(CibleDispense {
                    portee: "matiere".into(),
                    id: m,
                    libelle: format!("{libelle} (toute la matière)"),
                });
            }
        }
        for r in &rows {
            let libelle: String = r.get("matiere_libelle");
            let jour: i16 = r.get("jour_semaine");
            let (d, f): (chrono::NaiveTime, chrono::NaiveTime) =
                (r.get("heure_debut"), r.get("heure_fin"));
            let nom = JOURS.get((jour - 1).max(0) as usize).copied().unwrap_or("");
            vues.push(CibleDispense {
                portee: "cours".into(),
                id: r.get("id"),
                libelle: format!(
                    "{libelle} · {nom} {}–{}",
                    d.format("%H:%M"),
                    f.format("%H:%M")
                ),
            });
        }
        Ok(vues)
    }

    /// Pose une dispense de présence. Vie scolaire et direction (`appel.corriger`) pour toute portée ; le professeur qui a la
    /// main sur l'appel pour **sa séance** seulement (AS-162).
    pub async fn dispense_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: PoserDispense,
    ) -> Result<DispenseVue, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, acteur, role, Action::AppelCorriger)
            .await?;
        let intitule = intitule_net(p.intitule.as_deref())?;
        if !PORTEES.contains(&p.portee.as_str()) {
            return Err(invalide("portée inconnue"));
        }
        let (mut debut, mut fin) = (p.debut, p.fin);
        if p.portee == "seance" {
            let Some(seance) = p.seance_id else {
                return Err(invalide("séance obligatoire"));
            };
            if p.matiere_id.is_some() || p.cours_id.is_some() {
                return Err(invalide("portée incohérente"));
            }
            // L'accès à l'appel est celui du pointage : le professeur de la séance, la vie scolaire.
            let appel =
                self.appel_v2_lu(etab, seance, acteur, role)
                    .await
                    .map_err(|e| match e {
                        EntDbError::Forbidden => introuvable(),
                        autre => autre,
                    })?;
            if !gere && !appel.lignes.iter().any(|l| l.eleve_id == p.eleve_id) {
                return Err(introuvable());
            }
            if !appel.lignes.iter().any(|l| l.eleve_id == p.eleve_id) {
                return Err(invalide("cet élève n'est pas dans cet appel"));
            }
            debut = appel.jour;
            fin = appel.jour;
        } else if !gere {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let aujourdhui = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        periode_valable(debut, fin, aujourdhui)?;
        self.eleve_existe_as8(&mut tx, etab, p.eleve_id).await?;
        if p.portee != "seance" {
            if p.seance_id.is_some() {
                return Err(invalide("portée incohérente"));
            }
            self.cible_dispense_existe(&mut tx, etab, &p.portee, p.matiere_id, p.cours_id)
                .await?;
        }
        let doublon: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_asd_dispense
              WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'active' AND debut <= $4 AND fin >= $3
                AND portee = $5 AND matiere_id IS NOT DISTINCT FROM $6 AND cours_id IS NOT DISTINCT FROM $7
                AND seance_id IS NOT DISTINCT FROM $8)",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .bind(debut)
        .bind(fin)
        .bind(&p.portee)
        .bind(p.matiere_id)
        .bind(p.cours_id)
        .bind(p.seance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if doublon {
            return Err(conflit(
                "une dispense active couvre déjà cette portée sur ces dates",
            ));
        }
        let id = Uuid::new_v4();
        Self::inserer_dispense(
            &mut tx,
            etab,
            id,
            &p,
            debut,
            fin,
            intitule.as_deref(),
            "decision",
            None,
            acteur,
        )
        .await?;
        let vue = Self::dispense_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        if debut <= aujourdhui && aujourdhui <= fin {
            self.rafraichir_appels_ouverts_eleve(etab, p.eleve_id, aujourdhui)
                .await?;
        }
        Ok(vue)
    }

    #[allow(clippy::too_many_arguments)]
    async fn inserer_dispense(
        tx: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
        p: &PoserDispense,
        debut: NaiveDate,
        fin: NaiveDate,
        intitule: Option<&str>,
        origine: &str,
        demande: Option<Uuid>,
        acteur: Uuid,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ent_asd_dispense
                (id, etablissement_id, eleve_id, portee, matiere_id, cours_id, seance_id, debut, fin, presence_requise,
                 intitule, origine, demande_id, decide_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(id)
        .bind(etab)
        .bind(p.eleve_id)
        .bind(&p.portee)
        .bind(p.matiere_id)
        .bind(p.cours_id)
        .bind(p.seance_id)
        .bind(debut)
        .bind(fin)
        .bind(p.presence_requise)
        .bind(intitule)
        .bind(origine)
        .bind(demande)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Self::version_dispense(tx, etab, id, "posee", None, Some(fin), acteur).await
    }

    async fn version_dispense(
        tx: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
        evenement: &str,
        avant: Option<NaiveDate>,
        apres: Option<NaiveDate>,
        acteur: Uuid,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ent_asd_dispense_version (id, etablissement_id, dispense_id, evenement, fin_avant, fin_apres, auteur_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(evenement)
        .bind(avant)
        .bind(apres)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Ok(())
    }

    async fn dispense_vue(
        tx: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<DispenseVue, EntDbError> {
        sqlx::query_as::<_, DispenseVue>(&sql_dispenses("AND d.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)
    }

    /// Termine une dispense (AS-163) : annulée si elle n'a pas commencé, sinon raccourcie à la veille de `a_partir_du`
    /// (aujourd'hui par défaut). Vie scolaire et direction.
    pub async fn dispense_terminer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        t: TerminerDispense,
    ) -> Result<DispenseVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelCorriger)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let aujourdhui = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let (eleve, debut, fin, etat): (Uuid, NaiveDate, NaiveDate, String) = sqlx::query_as(
            "SELECT eleve_id, debut, fin, etat FROM ent_asd_dispense WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "active" {
            return Err(conflit("cette dispense est déjà terminée"));
        }
        let a_partir = t.a_partir_du.unwrap_or(aujourdhui);
        if a_partir > fin {
            return Err(conflit("elle se termine déjà avant cette date"));
        }
        let (nouvel_etat, nouvelle_fin, evenement) = if a_partir <= debut {
            ("annulee", fin, "annulee")
        } else {
            let f = a_partir.pred_opt().ok_or(invalide("date invalide"))?;
            (
                if f < aujourdhui { "close" } else { "active" },
                f,
                if a_partir <= aujourdhui {
                    "close"
                } else {
                    "raccourcie"
                },
            )
        };
        sqlx::query("UPDATE ent_asd_dispense SET etat = $3, fin = $4, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(nouvel_etat)
            .bind(nouvelle_fin)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        Self::version_dispense(
            &mut tx,
            etab,
            id,
            evenement,
            Some(fin),
            Some(nouvelle_fin),
            acteur,
        )
        .await?;
        let vue = Self::dispense_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        if debut <= aujourdhui && aujourdhui <= fin {
            self.rafraichir_appels_ouverts_eleve(etab, eleve, aujourdhui)
                .await?;
        }
        Ok(vue)
    }

    /// Dispenses de l'établissement (AS-167) : vie scolaire et direction ; filtre sur un élève, ou seulement les actives
    /// non échues.
    pub async fn dispenses_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
        actives: bool,
    ) -> Result<Vec<DispenseVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelCorriger)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let aujourdhui = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let rows = sqlx::query_as::<_, DispenseVue>(&sql_dispenses("AND ($2::uuid IS NULL OR d.eleve_id = $2) AND (NOT $3 OR (d.etat = 'active' AND d.fin >= $4))"))
            .bind(etab)
            .bind(eleve)
            .bind(actives)
            .bind(aujourdhui)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        Ok(rows)
    }

    /// Dispenses de son enfant (famille) ou de soi (élève) : la décision et les dates, rien d'autre.
    pub async fn dispenses_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<DispenseVue>, EntDbError> {
        if self
            .qualite_famille(etab, acteur, role, eleve, true)
            .await?
            .is_none()
        {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query_as::<_, DispenseVue>(&sql_dispenses(
            "AND d.eleve_id = $2 AND d.etat <> 'annulee'",
        ))
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows)
    }

    /// Demande de dispense (AS-161) : responsable habilité ou élève majeur ; matière ou cours, dates à venir.
    pub async fn dispense_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DemandeDispense,
    ) -> Result<DemandeDispenseVue, EntDbError> {
        if self
            .qualite_famille(etab, acteur, role, d.eleve_id, false)
            .await?
            .is_none()
        {
            return Err(introuvable());
        }
        let intitule = intitule_net(d.intitule.as_deref())?;
        if !matches!(d.portee.as_str(), "matiere" | "cours") {
            return Err(invalide("la demande porte sur une matière ou un cours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let aujourdhui = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        periode_valable(d.debut, d.fin, aujourdhui)?;
        if (d.fin - d.debut).num_days() > 120 {
            return Err(invalide("120 jours au plus par demande"));
        }
        self.cible_dispense_existe(&mut tx, etab, &d.portee, d.matiere_id, d.cours_id)
            .await?;
        let doublon: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_asd_demande WHERE etablissement_id = $1 AND eleve_id = $2 AND type = 'dispense'
                             AND etat = 'en_attente' AND jour_debut <= $4 AND jour_fin >= $3
                             AND portee = $5 AND matiere_id IS NOT DISTINCT FROM $6 AND cours_id IS NOT DISTINCT FROM $7)",
        )
        .bind(etab)
        .bind(d.eleve_id)
        .bind(d.debut)
        .bind(d.fin)
        .bind(&d.portee)
        .bind(d.matiere_id)
        .bind(d.cours_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if doublon {
            return Err(conflit(
                "une demande est déjà en attente pour cette portée et ces dates",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_asd_demande
                (id, etablissement_id, eleve_id, type, jour_debut, jour_fin, demandeur_user_id, portee, matiere_id, cours_id, intitule)
             VALUES ($1,$2,$3,'dispense',$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(d.eleve_id)
        .bind(d.debut)
        .bind(d.fin)
        .bind(acteur)
        .bind(&d.portee)
        .bind(d.matiere_id)
        .bind(d.cours_id)
        .bind(intitule.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let vue = Self::demande_dispense_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    async fn demande_dispense_vue(
        tx: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<DemandeDispenseVue, EntDbError> {
        sqlx::query_as::<_, DemandeDispenseVue>(&sql_demandes("AND m.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)
    }

    /// Demandes de dispense : la vie scolaire et la direction voient la file ; la famille ou l'élève celles de son enfant
    /// (`eleve` obligatoire) ; tout autre acteur reçoit « introuvable ».
    pub async fn demandes_dispense_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DemandeDispenseVue>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::AppelCorriger)
            .await?
        {
            let Some(e) = eleve else {
                return Err(introuvable());
            };
            if self
                .qualite_famille(etab, acteur, role, e, true)
                .await?
                .is_none()
            {
                return Err(introuvable());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query_as::<_, DemandeDispenseVue>(&sql_demandes(
            "AND ($2::uuid IS NULL OR m.eleve_id = $2)",
        ))
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows)
    }

    /// Décide d'une demande de dispense : accordée (la vie scolaire fixe la présence requise : la dispense est posée) ou
    /// refusée (code obligatoire). Vie scolaire et direction.
    pub async fn dispense_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        d: DecisionDispense,
    ) -> Result<DemandeDispenseVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelCorriger)
            .await?;
        let (etat, code, requise) = match d.decision.as_str() {
            "accordee" => (
                "accordee",
                "accordee".to_string(),
                Some(
                    d.presence_requise
                        .ok_or(invalide("dire si la présence reste requise"))?,
                ),
            ),
            "refusee" => {
                let c = d.decision_code.clone().unwrap_or_default();
                if !REFUS_DEMANDE.contains(&c.as_str()) {
                    return Err(invalide("un refus porte un code de décision (refusee_*)"));
                }
                ("refusee", c, None)
            }
            _ => return Err(invalide("décision inconnue")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let aujourdhui = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let r = sqlx::query(
            "SELECT eleve_id, jour_debut, jour_fin, portee, matiere_id, cours_id, intitule, etat
               FROM ent_asd_demande WHERE etablissement_id = $1 AND id = $2 AND type = 'dispense' FOR UPDATE",
        )
        .bind(etab)
        .bind(demande)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if r.get::<String, _>("etat") != "en_attente" {
            return Err(conflit("demande déjà décidée ou retirée"));
        }
        let eleve: Uuid = r.get("eleve_id");
        let (jd, jf): (NaiveDate, NaiveDate) = (r.get("jour_debut"), r.get("jour_fin"));
        let mut dispense: Option<Uuid> = None;
        let mut debut_pose = jd;
        if let Some(requise) = requise {
            // Une demande décidée après son début commence aujourd'hui : jamais rétroactive.
            debut_pose = jd.max(aujourdhui);
            if jf < debut_pose {
                return Err(conflit("la période demandée est passée"));
            }
            let portee: String = r.get("portee");
            let p = PoserDispense {
                eleve_id: eleve,
                portee,
                matiere_id: r.get("matiere_id"),
                cours_id: r.get("cours_id"),
                seance_id: None,
                debut: debut_pose,
                fin: jf,
                presence_requise: requise,
                intitule: r.get("intitule"),
            };
            periode_valable(debut_pose, jf, aujourdhui)?;
            let id = Uuid::new_v4();
            Self::inserer_dispense(
                &mut tx,
                etab,
                id,
                &p,
                debut_pose,
                jf,
                p.intitule.as_deref(),
                "demande",
                Some(demande),
                acteur,
            )
            .await?;
            dispense = Some(id);
        }
        sqlx::query(
            "UPDATE ent_asd_demande SET etat = $3, decision_code = $4, decide_par = $5, decide_le = now(),
                    dispense_id = $6, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(demande)
        .bind(etat)
        .bind(&code)
        .bind(acteur)
        .bind(dispense)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let vue = Self::demande_dispense_vue(&mut tx, etab, demande).await?;
        tx.commit().await.map_err(db)?;
        if dispense.is_some() && debut_pose <= aujourdhui && aujourdhui <= jf {
            self.rafraichir_appels_ouverts_eleve(etab, eleve, aujourdhui)
                .await?;
        }
        Ok(vue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }

    #[test]
    fn periode_jamais_retroactive_ni_au_dela_de_l_annee() {
        let auj = j(2026, 12, 14);
        assert!(periode_valable(auj, j(2027, 6, 30), auj).is_ok());
        assert!(
            periode_valable(j(2026, 12, 13), j(2026, 12, 20), auj).is_err(),
            "rétroactive"
        );
        assert!(
            periode_valable(auj, j(2027, 8, 1), auj).is_err(),
            "au-delà du 31 juillet"
        );
        assert!(
            periode_valable(j(2027, 1, 5), j(2027, 1, 4), auj).is_err(),
            "fin avant début"
        );
    }

    #[test]
    fn intitule_neutre_et_borne() {
        assert_eq!(intitule_net(None).unwrap(), None);
        assert_eq!(intitule_net(Some("   ")).unwrap(), None);
        assert_eq!(
            intitule_net(Some(" Piscine\tdu jeudi "))
                .unwrap()
                .as_deref(),
            Some("Piscine du jeudi")
        );
        assert!(intitule_net(Some(&"x".repeat(81))).is_err());
    }
}
