//! Continuité pédagogique (socle 33, §13.2 à §13.4), lot VI7 : activation, suivi, désactivation, bilan.
//!
//! * R-VI27 : rien ne s'active seul ; la direction décide (confirmation exigée).
//! * R-VI28 : la liste « à contacter en priorité » n'a aucun motif. R-VI29 : le tableau n'a ni note, ni score.
//! * R-VI39 : « fermeture aujourd'hui » en un geste, l'organisation fine suit.
//! * CVI-69 : des activations qui se chevauchent se cumulent (union des périmètres).
//! * Les séances en distance sont **proposées** (lecture de l'emploi du temps) : le geste reste au socle 10.

use crate::internat_nuit::{conflit, db};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::visio_continuite_plan::{annee_en_cours, journal_continuite, TYPES_SCENARIO};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use domain_eleve::horloge::date_paris;
use domain_eleve::DomainError;
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::{BTreeSet, HashSet};
use uuid::Uuid;

pub const MOTIFS: [&str; 5] = ["intemperies", "epidemie", "travaux", "securite", "autre"];
pub const MOYENS: [&str; 6] = [
    "visio",
    "message",
    "telephone",
    "visite",
    "sur_place",
    "autre",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Perimetre {
    /// `etablissement`, `niveau` ou `classe`.
    pub type_perimetre: String,
    pub cible_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemandeActivation {
    pub scenario: String,
    pub motif: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub perimetres: Vec<Perimetre>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Activation {
    pub id: Uuid,
    pub scenario_type: String,
    pub motif_code: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub desactivee_le: Option<DateTime<Utc>>,
}

/// Aperçu des effets (N3) : ce que l'activation toucherait, sans rien écrire.
#[derive(Debug, Clone, Serialize)]
pub struct ApercuActivation {
    pub eleves: i64,
    pub classes: i64,
    pub seances_proposees: i64,
    pub plan_valide: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SeanceProposee {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: chrono::NaiveTime,
    pub heure_fin: chrono::NaiveTime,
    pub classe: String,
    pub matiere_libelle: String,
}

/// R-VI29 : par classe, des nombres seulement.
#[derive(Debug, Clone, Serialize)]
pub struct LigneTableau {
    pub classe_id: Uuid,
    pub classe: String,
    pub effectif: i64,
    pub contactes: i64,
    pub non_joints: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EleveNomme {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PretOuvert {
    pub eleve_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub retour_prevu: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct JourContinuite {
    pub eleve_id: Uuid,
    pub scenario: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub demi_groupe: Option<String>,
    pub dernier_contact: Option<DateTime<Utc>>,
    pub seances: Vec<SeanceProposee>,
}

/// Lundi de la semaine de `jour`.
pub fn lundi(jour: NaiveDate) -> NaiveDate {
    jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()))
}

async fn activation_par_id(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Activation, EntDbError> {
    sqlx::query_as(
        "SELECT id, scenario_type, motif_code, debut, fin, desactivee_le FROM ent_continuite_activation \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(DomainError::NotFound))
}

async fn perimetres_de(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<Perimetre>, EntDbError> {
    let l: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT type, cible_id FROM ent_continuite_activation_perimetre WHERE etablissement_id = $1 AND activation_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(type_perimetre, cible_id)| Perimetre {
            type_perimetre,
            cible_id,
        })
        .collect())
}

/// Élèves d'un périmètre au `jour`.
pub(crate) async fn eleves_du_perimetre(
    c: &mut PgConnection,
    etab: Uuid,
    perimetres: &[Perimetre],
    jour: NaiveDate,
) -> Result<BTreeSet<Uuid>, EntDbError> {
    let mut out = BTreeSet::new();
    for p in perimetres {
        let cibles: Vec<Uuid> = p.cible_id.into_iter().collect();
        out.extend(
            crate::campagnes::eleves_de_audience(c, etab, &p.type_perimetre, &cibles, jour).await?,
        );
    }
    Ok(out)
}

async fn classes_du_perimetre(
    c: &mut PgConnection,
    etab: Uuid,
    perimetres: &[Perimetre],
    annee: Uuid,
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    let tout = perimetres
        .iter()
        .any(|p| p.type_perimetre == "etablissement");
    let niveaux: Vec<Uuid> = perimetres
        .iter()
        .filter(|p| p.type_perimetre == "niveau")
        .filter_map(|p| p.cible_id)
        .collect();
    let classes: Vec<Uuid> = perimetres
        .iter()
        .filter(|p| p.type_perimetre == "classe")
        .filter_map(|p| p.cible_id)
        .collect();
    sqlx::query_as(
        "SELECT id, libelle FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 \
            AND ($3 OR niveau_id = ANY($4) OR id = ANY($5)) ORDER BY lower(libelle), id",
    )
    .bind(etab)
    .bind(annee)
    .bind(tout)
    .bind(&niveaux)
    .bind(&classes)
    .fetch_all(c)
    .await
    .map_err(db)
}

async fn seances_des_classes(
    c: &mut PgConnection,
    etab: Uuid,
    classes: &[Uuid],
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Vec<SeanceProposee>, EntDbError> {
    sqlx::query_as(
        "SELECT id, jour, heure_debut, heure_fin, classe, matiere_libelle FROM ent_edt_seance \
          WHERE etablissement_id = $1 AND classe_id = ANY($2) AND jour BETWEEN $3 AND $4 AND statut <> 'annulee' \
          ORDER BY jour, heure_debut, classe LIMIT 2000",
    )
    .bind(etab)
    .bind(classes)
    .bind(du)
    .bind(au)
    .fetch_all(c)
    .await
    .map_err(db)
}

/// Fenêtre de propositions : de `debut` à `fin`, à défaut deux semaines.
fn fenetre(debut: NaiveDate, fin: Option<NaiveDate>) -> (NaiveDate, NaiveDate) {
    (debut, fin.unwrap_or(debut + Duration::days(13)))
}

fn controler_demande(d: &DemandeActivation) -> Result<(), EntDbError> {
    let perimetres_ok = !d.perimetres.is_empty()
        && d.perimetres.len() <= 100
        && d.perimetres
            .iter()
            .all(|p| match p.type_perimetre.as_str() {
                "etablissement" => p.cible_id.is_none(),
                "niveau" | "classe" => p.cible_id.is_some(),
                _ => false,
            });
    if !TYPES_SCENARIO.contains(&d.scenario.as_str())
        || !MOTIFS.contains(&d.motif.as_str())
        || d.fin.is_some_and(|f| f < d.debut)
        || !perimetres_ok
    {
        return Err(EntDbError::SaisieInvalide(
            "activation : scénario, motif, dates ou périmètre invalides",
        ));
    }
    Ok(())
}

async fn valider_cibles(
    c: &mut PgConnection,
    etab: Uuid,
    perimetres: &[Perimetre],
) -> Result<(), EntDbError> {
    for p in perimetres {
        let cibles: Vec<Uuid> = p.cible_id.into_iter().collect();
        crate::campagnes::valider_audience(c, etab, &p.type_perimetre, &cibles).await?;
    }
    Ok(())
}

async fn inserer_perimetres(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    perimetres: &[Perimetre],
) -> Result<(), EntDbError> {
    for p in perimetres {
        sqlx::query(
            "INSERT INTO ent_continuite_activation_perimetre (id, etablissement_id, activation_id, type, cible_id) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&p.type_perimetre)
        .bind(p.cible_id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Activations en cours au `jour`.
async fn actives(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Activation>, EntDbError> {
    sqlx::query_as(
        "SELECT id, scenario_type, motif_code, debut, fin, desactivee_le FROM ent_continuite_activation \
          WHERE etablissement_id = $1 AND desactivee_le IS NULL AND debut <= $2 AND (fin IS NULL OR fin >= $2) ORDER BY decide_le",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(c)
    .await
    .map_err(db)
}

/// L'élève est-il dans le périmètre d'une continuité active au `jour` ?
pub(crate) async fn eleve_en_continuite(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    for a in actives(c, etab, jour).await? {
        let p = perimetres_de(c, etab, a.id).await?;
        if eleves_du_perimetre(c, etab, &p, jour)
            .await?
            .contains(&eleve)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

impl PgEnt {
    async fn continuite_portee_suivi(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Option<HashSet<Uuid>>, EntDbError> {
        let p = self
            .eleves_autorises(etab, acteur, role, Action::ContinuiteSuivre)
            .await?;
        if p.as_ref().is_some_and(|s| s.is_empty()) {
            return Err(EntDbError::Forbidden);
        }
        Ok(p)
    }

    /// Aperçu des effets avant activation (aucune écriture).
    pub async fn continuite_apercu_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: &DemandeActivation,
        maintenant: DateTime<Utc>,
    ) -> Result<ApercuActivation, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        controler_demande(d)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        valider_cibles(&mut tx, etab, &d.perimetres).await?;
        let annee = annee_en_cours(&mut tx, etab, date_paris(maintenant)).await?;
        let eleves = eleves_du_perimetre(&mut tx, etab, &d.perimetres, d.debut).await?;
        let classes: Vec<Uuid> = classes_du_perimetre(&mut tx, etab, &d.perimetres, annee)
            .await?
            .into_iter()
            .map(|c| c.0)
            .collect();
        let (du, au) = fenetre(d.debut, d.fin);
        let seances = seances_des_classes(&mut tx, etab, &classes, du, au).await?;
        let plan_valide: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_continuite_plan WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'valide')",
        )
        .bind(etab)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ApercuActivation {
            eleves: eleves.len() as i64,
            classes: classes.len() as i64,
            seances_proposees: seances.len() as i64,
            plan_valide,
        })
    }

    /// VIS-210 : activer un scénario (geste humain confirmé, R-VI27). Un plan non validé n'empêche pas (CVI-54).
    pub async fn continuite_activer_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: &DemandeActivation,
        confirme: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        if !confirme {
            return Err(conflit("activation à confirmer après lecture de l'aperçu"));
        }
        controler_demande(d)?;
        let jour = date_paris(maintenant);
        if d.fin.unwrap_or(d.debut) < jour {
            return Err(EntDbError::SaisieInvalide("la période est déjà passée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        valider_cibles(&mut tx, etab, &d.perimetres).await?;
        let annee = annee_en_cours(&mut tx, etab, jour).await?;
        let plan: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_continuite_plan WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'valide'",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_continuite_activation (id, etablissement_id, plan_id, scenario_type, motif_code, debut, fin, decide_par, decide_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(plan)
        .bind(&d.scenario)
        .bind(&d.motif)
        .bind(d.debut)
        .bind(d.fin)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        inserer_perimetres(&mut tx, etab, id, &d.perimetres).await?;
        journal_continuite(&mut tx, etab, plan, Some(id), acteur, "activee", maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// VIS-249, R-VI39 : « fermeture aujourd'hui » (ou demain) en un geste : tout l'établissement à distance ce jour-là.
    pub async fn continuite_fermeture_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        motif: &str,
        confirme: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let d = DemandeActivation {
            scenario: "distance_totale".into(),
            motif: motif.into(),
            debut: jour,
            fin: Some(jour),
            perimetres: vec![Perimetre {
                type_perimetre: "etablissement".into(),
                cible_id: None,
            }],
        };
        self.continuite_activer_a(etab, acteur, role, &d, confirme, maintenant)
            .await
    }

    /// VIS-223 : prolonger ou changer le périmètre d'une activation en cours ou à venir.
    pub async fn continuite_modifier_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        fin: Option<NaiveDate>,
        perimetres: Option<&[Perimetre]>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        if a.desactivee_le.is_some() {
            return Err(conflit("cette activation est terminée"));
        }
        if fin.is_some_and(|f| f < a.debut) {
            return Err(EntDbError::SaisieInvalide("la fin précède le début"));
        }
        if let Some(p) = perimetres {
            controler_demande(&DemandeActivation {
                scenario: a.scenario_type.clone(),
                motif: a.motif_code.clone(),
                debut: a.debut,
                fin,
                perimetres: p.to_vec(),
            })?;
            valider_cibles(&mut tx, etab, p).await?;
            sqlx::query("DELETE FROM ent_continuite_activation_perimetre WHERE etablissement_id = $1 AND activation_id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            inserer_perimetres(&mut tx, etab, id, p).await?;
        }
        sqlx::query("UPDATE ent_continuite_activation SET fin = $3, updated_at = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(fin)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journal_continuite(
            &mut tx,
            etab,
            None,
            Some(id),
            acteur,
            "modifiee",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// VIS-224 : désactiver. La liste prioritaire et les contacts restent ; le bilan devient possible.
    pub async fn continuite_desactiver_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_continuite_activation SET desactivee_le = $3, desactivee_par = $4, updated_at = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND desactivee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            activation_par_id(&mut tx, etab, id).await?;
            return Err(conflit("cette activation est déjà terminée"));
        }
        journal_continuite(
            &mut tx,
            etab,
            None,
            Some(id),
            acteur,
            "desactivee",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Activations en cours ou à venir (personnels).
    pub async fn continuite_activations_a(
        &self,
        etab: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Activation>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id, scenario_type, motif_code, debut, fin, desactivee_le FROM ent_continuite_activation \
              WHERE etablissement_id = $1 AND desactivee_le IS NULL AND (fin IS NULL OR fin >= $2) ORDER BY debut, decide_le",
        )
        .bind(etab)
        .bind(date_paris(maintenant))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// VIS-211 : les séances à passer en distance ou en autonomie (proposition ; le geste reste au socle 10).
    pub async fn continuite_seances_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<SeanceProposee>, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        let p = perimetres_de(&mut tx, etab, id).await?;
        let annee = annee_en_cours(&mut tx, etab, a.debut).await?;
        let classes: Vec<Uuid> = classes_du_perimetre(&mut tx, etab, &p, annee)
            .await?
            .into_iter()
            .map(|c| c.0)
            .collect();
        let (du, au) = fenetre(a.debut, a.fin);
        let v = seances_des_classes(&mut tx, etab, &classes, du, au).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// VIS-214 : « vos séances à distance » d'un professeur, sur les sept jours à venir.
    pub async fn continuite_mes_seances_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<SeanceProposee>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let jour = date_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_en_cours(&mut tx, etab, jour).await?;
        let mut vues = BTreeSet::new();
        let mut out = Vec::new();
        for a in actives(&mut tx, etab, jour).await? {
            let p = perimetres_de(&mut tx, etab, a.id).await?;
            let classes: Vec<Uuid> = classes_du_perimetre(&mut tx, etab, &p, annee)
                .await?
                .into_iter()
                .map(|c| c.0)
                .collect();
            let fin = a.fin.map_or(jour + Duration::days(6), |f| {
                f.min(jour + Duration::days(6))
            });
            let v: Vec<SeanceProposee> = sqlx::query_as(
                "SELECT id, jour, heure_debut, heure_fin, classe, matiere_libelle FROM ent_edt_seance \
                  WHERE etablissement_id = $1 AND classe_id = ANY($2) AND jour BETWEEN $3 AND $4 AND statut <> 'annulee' \
                    AND COALESCE(remplacant_user_id, prof_user_id) = $5 ORDER BY jour, heure_debut",
            )
            .bind(etab)
            .bind(&classes)
            .bind(jour)
            .bind(fin)
            .bind(acteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.extend(v.into_iter().filter(|s| vues.insert(s.id)));
        }
        tx.commit().await.map_err(db)?;
        out.sort_by_key(|s| (s.jour, s.heure_debut));
        Ok(out)
    }

    /// VIS-212 : demi-groupes A / B par classe, en alternant l'ordre alphabétique (remplace les précédents).
    pub async fn continuite_demi_groupes_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<u64, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        if a.scenario_type != "hybride_demi_groupes" || a.desactivee_le.is_some() {
            return Err(conflit(
                "les demi-groupes concernent un scénario hybride en cours",
            ));
        }
        let p = perimetres_de(&mut tx, etab, id).await?;
        let annee = annee_en_cours(&mut tx, etab, a.debut).await?;
        sqlx::query("DELETE FROM ent_continuite_demi_groupe_eleve WHERE etablissement_id = $1 AND activation_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mut n = 0;
        for (classe, _) in classes_du_perimetre(&mut tx, etab, &p, annee).await? {
            n += sqlx::query(
                "INSERT INTO ent_continuite_demi_groupe_eleve (etablissement_id, activation_id, classe_id, eleve_id, code) \
                 SELECT $1, $2, $3, x.id, CASE WHEN x.rang % 2 = 1 THEN 'A' ELSE 'B' END FROM \
                   (SELECT e.id, row_number() OVER (ORDER BY lower(e.nom), lower(e.prenom), e.id) AS rang FROM ent_eleve e \
                     WHERE e.etablissement_id = $1 AND EXISTS (SELECT 1 FROM ent_affectation f WHERE f.etablissement_id = $1 \
                           AND f.eleve_id = e.id AND f.classe_id = $3 AND f.date_debut <= $4 AND (f.date_fin IS NULL OR f.date_fin >= $4))) x \
                 ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(classe)
            .bind(a.debut)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Ajustement manuel d'un demi-groupe.
    pub async fn continuite_demi_groupe_deplacer_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleve: Uuid,
        code: &str,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        if !matches!(code, "A" | "B") {
            return Err(EntDbError::SaisieInvalide("demi-groupe : A ou B"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_continuite_demi_groupe_eleve SET code = $4, updated_at = now() \
              WHERE etablissement_id = $1 AND activation_id = $2 AND eleve_id = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .bind(code)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)
    }

    /// VIS-215 : projet d'annonce aux familles (texte à relire ; **aucun envoi** ici).
    pub async fn continuite_annonce_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        let mode = match a.scenario_type.as_str() {
            "distance_totale" | "classe_fermee" => "l'enseignement se poursuit à distance",
            _ => "les élèves sont accueillis par groupes, le reste du temps à distance",
        };
        let jusqu_au = a.fin.map_or(String::from("jusqu'à nouvel avis"), |f| {
            format!("jusqu'au {}", f.format("%d/%m/%Y"))
        });
        Ok(format!(
            "Madame, Monsieur,\n\nÀ partir du {} et {jusqu_au}, {mode}. Les travaux et les classes virtuelles sont indiqués dans \
             ScolIA. La caméra n'est jamais obligatoire. Si votre enfant n'a pas d'équipement, signalez-le dans ScolIA.\n",
            a.debut.format("%d/%m/%Y")
        ))
    }

    /// VIS-217 : « contact établi » (moyen seulement, jamais de contenu).
    pub async fn continuite_contact_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleve: Uuid,
        moyen: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let portee = self.continuite_portee_suivi(etab, acteur, role).await?;
        if !MOYENS.contains(&moyen) {
            return Err(EntDbError::SaisieInvalide("moyen de contact inconnu"));
        }
        if portee.is_some_and(|p| !p.contains(&eleve)) {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let jour = date_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        if a.desactivee_le.is_some() || jour < a.debut || a.fin.is_some_and(|f| jour > f) {
            return Err(conflit("la continuité n'est pas active aujourd'hui"));
        }
        let p = perimetres_de(&mut tx, etab, id).await?;
        if !eleves_du_perimetre(&mut tx, etab, &p, jour)
            .await?
            .contains(&eleve)
        {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        sqlx::query(
            "INSERT INTO ent_continuite_contact (id, etablissement_id, activation_id, eleve_id, semaine, par_personne_id, moyen, le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .bind(lundi(jour))
        .bind(acteur)
        .bind(moyen)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Élèves (dans la portée) et, parmi eux, ceux joints la semaine de `jour`.
    async fn continuite_suivi_semaine(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        jour: NaiveDate,
    ) -> Result<(Vec<Uuid>, HashSet<Uuid>, Activation), EntDbError> {
        let portee = self.continuite_portee_suivi(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        let p = perimetres_de(&mut tx, etab, id).await?;
        let eleves: Vec<Uuid> = eleves_du_perimetre(&mut tx, etab, &p, jour.max(a.debut))
            .await?
            .into_iter()
            .filter(|e| portee.as_ref().is_none_or(|s| s.contains(e)))
            .collect();
        let joints: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT eleve_id FROM ent_continuite_contact WHERE etablissement_id = $1 AND activation_id = $2 AND semaine = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(lundi(jour))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok((eleves, joints.into_iter().collect(), a))
    }

    /// VIS-216 : tableau par classe, dans la portée de l'acteur (nombres seulement, R-VI29).
    pub async fn continuite_tableau_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<LigneTableau>, EntDbError> {
        let jour = date_paris(maintenant);
        let (eleves, joints, a) = self
            .continuite_suivi_semaine(etab, acteur, role, id, jour)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT c.id, c.libelle, f.eleve_id FROM ent_affectation f JOIN ent_classe c ON c.id = f.classe_id \
              AND c.etablissement_id = f.etablissement_id WHERE f.etablissement_id = $1 AND f.eleve_id = ANY($2) \
              AND f.date_debut <= $3 AND (f.date_fin IS NULL OR f.date_fin >= $3) ORDER BY c.libelle, c.id",
        )
        .bind(etab)
        .bind(&eleves)
        .bind(jour.max(a.debut))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut out: Vec<LigneTableau> = Vec::new();
        for (classe_id, classe, eleve) in lignes {
            if out.last().is_none_or(|l| l.classe_id != classe_id) {
                out.push(LigneTableau {
                    classe_id,
                    classe,
                    effectif: 0,
                    contactes: 0,
                    non_joints: 0,
                });
            }
            let l = out.last_mut().expect("ligne ajoutée juste avant");
            l.effectif += 1;
            if joints.contains(&eleve) {
                l.contactes += 1;
            } else {
                l.non_joints += 1;
            }
        }
        Ok(out)
    }

    /// VIS-218 : élèves non joints de la semaine, nommés, dans la portée.
    pub async fn continuite_non_joints_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<EleveNomme>, EntDbError> {
        let (eleves, joints, _) = self
            .continuite_suivi_semaine(etab, acteur, role, id, date_paris(maintenant))
            .await?;
        let restants: Vec<Uuid> = eleves.into_iter().filter(|e| !joints.contains(e)).collect();
        self.continuite_nommer(etab, &restants).await
    }

    async fn continuite_nommer(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
    ) -> Result<Vec<EleveNomme>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id AS eleve_id, nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY lower(nom), lower(prenom), id",
        )
        .bind(etab)
        .bind(eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// La liste prioritaire est tenue par le CPE et la direction : portée « établissement » exigée.
    async fn continuite_exiger_priorite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .continuite_portee_suivi(etab, acteur, role)
            .await?
            .is_some()
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// VIS-219 : inscrire ou retirer un élève de la liste prioritaire (aucun motif, R-VI28).
    pub async fn continuite_prioritaire_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        inscrire: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.continuite_exiger_priorite(etab, acteur, role).await?;
        let jour = date_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if inscrire {
            let n = sqlx::query(
                "INSERT INTO ent_continuite_prioritaire (id, etablissement_id, eleve_id, inscrit_par, debut) \
                 SELECT $1,$2,$3,$4,$5 WHERE EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $2 AND id = $3) \
                 ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(acteur)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(conflit("élève inconnu ou déjà inscrit"));
            }
        } else {
            sqlx::query(
                "UPDATE ent_continuite_prioritaire SET fin = GREATEST($3, debut), updated_at = $4 WHERE etablissement_id = $1 AND eleve_id = $2 AND fin IS NULL",
            )
            .bind(etab)
            .bind(eleve)
            .bind(jour)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }

    pub async fn continuite_prioritaires_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EleveNomme>, EntDbError> {
        self.continuite_exiger_priorite(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_continuite_prioritaire WHERE etablissement_id = $1 AND fin IS NULL")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.continuite_nommer(etab, &ids).await
    }

    /// Élève(s) « de » la personne : ses enfants rattachés (responsable) ou elle-même.
    async fn continuite_mes_eleves(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let sql = match Role::parse(role) {
            Some(Role::Parent) => "SELECT eleve_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND user_id = $2",
            Some(Role::Eleve) => "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
            _ => return Err(EntDbError::Forbidden),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_scalar(sql)
            .bind(etab)
            .bind(acteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// VIS-271 : déclarer (ou retirer) l'absence d'équipement pour son enfant ou pour soi.
    pub async fn continuite_sans_equipement_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        sans: bool,
    ) -> Result<(), EntDbError> {
        if !self
            .continuite_mes_eleves(etab, acteur, role)
            .await?
            .contains(&eleve)
        {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = if sans {
            "INSERT INTO ent_continuite_sans_equipement (etablissement_id, eleve_id, declare_par) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM ent_continuite_sans_equipement WHERE etablissement_id = $1 AND eleve_id = $2 AND $3::uuid IS NOT NULL"
        };
        sqlx::query(sql)
            .bind(etab)
            .bind(eleve)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// VIS-222, VIS-270 : élèves du périmètre déclarés sans équipement (liste d'accueil ; l'appel reste au socle 12).
    pub async fn continuite_accueil_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<EleveNomme>, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        let p = perimetres_de(&mut tx, etab, id).await?;
        let eleves: Vec<Uuid> = eleves_du_perimetre(&mut tx, etab, &p, a.debut)
            .await?
            .into_iter()
            .collect();
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_continuite_sans_equipement WHERE etablissement_id = $1 AND eleve_id = ANY($2)",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.continuite_nommer(etab, &ids).await
    }

    /// VIS-221 : prêts de matériel non rendus des élèves du périmètre (lecture du socle 44).
    pub async fn continuite_prets_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<PretOuvert>, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteActiver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        let p = perimetres_de(&mut tx, etab, id).await?;
        let eleves: Vec<Uuid> = eleves_du_perimetre(&mut tx, etab, &p, a.debut)
            .await?
            .into_iter()
            .collect();
        let v = sqlx::query_as(
            "SELECT p.eleve_id, b.etiquette, b.libelle, p.retour_prevu FROM ent_materiel_pret p \
               JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id \
              WHERE p.etablissement_id = $1 AND p.eleve_id = ANY($2) AND p.retour_le IS NULL ORDER BY p.retour_prevu, b.etiquette",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// VIS-225 : bilan après désactivation ; les chiffres sont calculés (élèves jamais joints, prêts non rendus).
    pub async fn continuite_bilan_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        texte: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(i32, i32), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > 8000 {
            return Err(EntDbError::SaisieInvalide(
                "bilan : texte requis (8 000 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activation_par_id(&mut tx, etab, id).await?;
        if a.desactivee_le.is_none() {
            return Err(conflit("le bilan se rédige après la désactivation"));
        }
        let p = perimetres_de(&mut tx, etab, id).await?;
        let eleves: Vec<Uuid> = eleves_du_perimetre(&mut tx, etab, &p, a.debut)
            .await?
            .into_iter()
            .collect();
        let (non_joints, materiel): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM unnest($3::uuid[]) e(id) WHERE NOT EXISTS (SELECT 1 FROM ent_continuite_contact c \
                       WHERE c.etablissement_id = $1 AND c.activation_id = $2 AND c.eleve_id = e.id)), \
                    (SELECT count(*) FROM ent_materiel_pret WHERE etablissement_id = $1 AND eleve_id = ANY($3) AND retour_le IS NULL)",
        )
        .bind(etab)
        .bind(id)
        .bind(&eleves)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (non_joints, materiel) = (non_joints as i32, materiel as i32);
        sqlx::query(
            "INSERT INTO ent_continuite_bilan (etablissement_id, activation_id, redige_par, texte, nb_eleves_non_joints, materiel_non_rendu) \
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (etablissement_id, activation_id) DO UPDATE SET redige_par = EXCLUDED.redige_par, \
               texte = EXCLUDED.texte, nb_eleves_non_joints = EXCLUDED.nb_eleves_non_joints, materiel_non_rendu = EXCLUDED.materiel_non_rendu, updated_at = now()",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(texte)
        .bind(non_joints)
        .bind(materiel)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_continuite(&mut tx, etab, None, Some(id), acteur, "bilan", maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok((non_joints, materiel))
    }

    /// VIS-226, VIS-272 : « aujourd'hui » en mode continuité, pour la famille ou l'élève.
    pub async fn continuite_aujourdhui_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<JourContinuite>, EntDbError> {
        let eleves = self.continuite_mes_eleves(etab, acteur, role).await?;
        let jour = date_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut out = Vec::new();
        for a in actives(&mut tx, etab, jour).await? {
            let p = perimetres_de(&mut tx, etab, a.id).await?;
            let concernes = eleves_du_perimetre(&mut tx, etab, &p, jour).await?;
            for eleve in eleves.iter().filter(|e| concernes.contains(e)) {
                let classes: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT classe_id FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL \
                       AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3)",
                )
                .bind(etab)
                .bind(eleve)
                .bind(jour)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let demi_groupe: Option<String> = sqlx::query_scalar(
                    "SELECT code FROM ent_continuite_demi_groupe_eleve WHERE etablissement_id = $1 AND activation_id = $2 AND eleve_id = $3",
                )
                .bind(etab)
                .bind(a.id)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let dernier_contact: Option<DateTime<Utc>> = sqlx::query_scalar(
                    "SELECT max(le) FROM ent_continuite_contact WHERE etablissement_id = $1 AND activation_id = $2 AND eleve_id = $3",
                )
                .bind(etab)
                .bind(a.id)
                .bind(eleve)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                let seances = seances_des_classes(&mut tx, etab, &classes, jour, jour).await?;
                out.push(JourContinuite {
                    eleve_id: *eleve,
                    scenario: a.scenario_type.clone(),
                    debut: a.debut,
                    fin: a.fin,
                    demi_groupe,
                    dernier_contact,
                    seances,
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}
