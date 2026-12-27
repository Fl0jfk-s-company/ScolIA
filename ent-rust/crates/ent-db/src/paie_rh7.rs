//! Socle 49 (paie), lot RH7 (`docs/socles/49_PAIE.md` §14, RHP-200 à 210, R-RH6) : santé et sécurité au travail, **sans donnée
//! médicale**.
//!
//! * **visites** (embauche, périodique, reprise, pré-reprise, suivi renforcé) : liste à demander au service de santé au travail,
//!   puis **avis** enregistré comme un code (`apte`, `apte_amenagements`, `inapte`), jamais un motif ni un diagnostic ;
//! * **aménagements de poste** : description **fonctionnelle** seulement ; un responsable ou le salarié lit la description et les
//!   dates, jamais la visite ni l'avis ; un garde-fou refuse les mots d'une cause médicale (best-effort, la règle reste humaine) ;
//! * **accidents du travail** : le fait (date, lieu codé), les déclarations et le signalement DSN ; aucune description de la
//!   blessure ; un accident avec arrêt appelle un signalement DSN sous 5 jours, un accident bénin va au registre ;
//! * **DUERP** : versions numérotées en ajout seul, conservées 40 ans (RR-13), consultation du CSE, plan d'actions de prévention ;
//! * **équipements de protection** remis et restitués, **affichages obligatoires** contrôlés (un passage = une ligne).
//!
//! Droits : `rh.sst.gerer` pour tout ce qui écrit et pour l'avis ; lecture d'un aménagement par `rh.dossier.lire` ou
//! `rh.sst.gerer` ; « mes aménagements » du salarié, sans identifiant. **Jamais sur son propre dossier** (visite, avis,
//! aménagement, accident, équipement). Hors de ce lot : tâches et notifications (socle 8), formations obligatoires (RH8), lien
//! avec les registres de sécurité du socle 44. [NV] Délais de déclaration d'accident à faire valider par le juriste (Q-RH5).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::{journaliser_detail, sql_nom_salarie};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_dsn::date::{jours_feries, Date};
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use ent_types::paie_rh7::*;
use sqlx::PgConnection;
use uuid::Uuid;

pub const MOTIFS_VISITE: [&str; 5] = [
    "embauche",
    "periodique",
    "reprise",
    "pre_reprise",
    "suivi_renforce",
];
pub const AVIS_RENDUS: [&str; 3] = ["apte", "apte_amenagements", "inapte"];
pub const LIEUX_ACCIDENT: [&str; 4] = ["etablissement", "trajet", "mission", "autre"];
pub const ETATS_ACTION: [&str; 4] = ["a_faire", "en_cours", "faite", "abandonnee"];
pub const AFFICHAGES: [&str; 9] = [
    "horaires",
    "inspection_travail",
    "sante_travail",
    "harcelement",
    "egalite",
    "danger_consignes_incendie",
    "convention_collective",
    "reglement_interieur",
    "secours_urgence",
];

/// Mots qui trahissent une cause ou un diagnostic médical dans un texte libre (R-RH6). Garde-fou, pas une garantie.
const MOTS_MEDICAUX: [&str; 12] = [
    "diagnostic",
    "maladie",
    "pathologie",
    "cancer",
    "depression",
    "dépression",
    "burn-out",
    "burnout",
    "diabete",
    "diabète",
    "medicament",
    "médicament",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn sans_motif_medical(texte: &str) -> Result<(), EntDbError> {
    let t = texte.to_lowercase();
    if MOTS_MEDICAUX.iter().any(|m| t.contains(m)) {
        return Err(refus(
            "description fonctionnelle seulement : aucune cause ni diagnostic médical",
        ));
    }
    Ok(())
}

fn texte_borne(t: &str, min: usize, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = t.trim();
    let n = t.chars().count();
    if n < min || n > max || t.chars().any(char::is_control) {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

fn vers_date(d: NaiveDate) -> Option<Date> {
    Date::new(
        d.year(),
        u8::try_from(d.month()).ok()?,
        u8::try_from(d.day()).ok()?,
    )
}

fn vers_chrono(d: Date) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(d.annee, u32::from(d.mois), u32::from(d.jour))
}

/// Deuxième jour après `d`, dimanches et jours fériés non compris (déclaration d'accident à la caisse sous 48 heures, CSS
/// R441-3) : **le samedi compte**.
fn deux_jours_ouvrables(d: NaiveDate) -> Option<NaiveDate> {
    let mut c = vers_date(d)?;
    let mut n = 0;
    while n < 2 {
        c = c.ajouter_jours(1);
        // jour_semaine : 0 = lundi … 6 = dimanche.
        if c.jour_semaine() != 6 && !jours_feries(c.annee).contains(&c) {
            n += 1;
        }
    }
    vers_chrono(c)
}

/// Le salarié est-il l'acteur ? (« jamais sur son propre dossier »).
async fn est_soi(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    actor: Uuid,
) -> Result<bool, EntDbError> {
    crate::paie_rh3b::est_soi_meme(conn, etab, salarie, actor).await
}

async fn matricule(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
) -> Result<String, EntDbError> {
    sqlx::query_scalar(
        "SELECT matricule FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Salarié existant et différent de l'acteur ; rend son matricule.
async fn cible(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    actor: Uuid,
) -> Result<String, EntDbError> {
    let m = matricule(conn, etab, salarie).await?;
    if est_soi(conn, etab, salarie, actor).await? {
        return Err(EntDbError::Forbidden);
    }
    Ok(m)
}

#[derive(sqlx::FromRow)]
struct LigneVisite {
    id: Uuid,
    salarie_id: Uuid,
    matricule: String,
    motif: String,
    etat: String,
    demandee_le: Option<NaiveDate>,
    prevue_le: Option<NaiveDate>,
    realisee_le: Option<NaiveDate>,
    avis: String,
}

impl From<LigneVisite> for VisiteDto {
    fn from(l: LigneVisite) -> Self {
        VisiteDto {
            id: l.id,
            salarie_id: l.salarie_id,
            matricule: l.matricule,
            motif: l.motif,
            etat: l.etat,
            demandee_le: l.demandee_le,
            prevue_le: l.prevue_le,
            realisee_le: l.realisee_le,
            avis: l.avis,
        }
    }
}

const SELECT_VISITE: &str = "SELECT v.id, v.salarie_id, s.matricule, v.motif, v.etat, v.demandee_le, v.prevue_le, v.realisee_le, v.avis \
     FROM ent_rh_visite v JOIN ent_rh_salarie s ON s.etablissement_id = v.etablissement_id AND s.id = v.salarie_id";

#[derive(sqlx::FromRow)]
struct LigneAccident {
    id: Uuid,
    salarie_id: Uuid,
    matricule: String,
    survenu_le: NaiveDate,
    lieu: String,
    benin: bool,
    arret_travail: bool,
    declaration_due_le: NaiveDate,
    declaree_le: Option<NaiveDate>,
    signalement_dsn_du_le: Option<NaiveDate>,
    signalement_dsn_fait_le: Option<NaiveDate>,
}

impl From<LigneAccident> for AccidentDto {
    fn from(l: LigneAccident) -> Self {
        AccidentDto {
            id: l.id,
            salarie_id: l.salarie_id,
            matricule: l.matricule,
            survenu_le: l.survenu_le,
            lieu: l.lieu,
            benin: l.benin,
            arret_travail: l.arret_travail,
            declaration_due_le: l.declaration_due_le,
            declaree_le: l.declaree_le,
            signalement_dsn_du_le: l.signalement_dsn_du_le,
            signalement_dsn_fait_le: l.signalement_dsn_fait_le,
        }
    }
}

const SELECT_ACCIDENT: &str = "SELECT a.id, a.salarie_id, s.matricule, a.survenu_le, a.lieu, a.benin, a.arret_travail, a.declaration_due_le, \
     a.declaree_le, a.signalement_dsn_du_le, a.signalement_dsn_fait_le \
     FROM ent_rh_accident a JOIN ent_rh_salarie s ON s.etablissement_id = a.etablissement_id AND s.id = a.salarie_id";

impl PgEnt {
    async fn sst_exiger(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhSstGerer).await
    }

    // ───────────────────────── Visites et avis ─────────────────────────

    /// Ajoute une visite « à demander » (`rh.sst.gerer`).
    pub async fn rh_demander_visite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &DemanderVisiteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<VisiteDto, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        if !MOTIFS_VISITE.contains(&s.motif.as_str()) {
            return Err(refus("motif de visite inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let m = cible(&mut tx, etab, s.salarie_id, actor).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_visite (id, etablissement_id, salarie_id, motif, prevue_le, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(&s.motif)
        .bind(s.prevue_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_visite_creee",
            Some(s.salarie_id),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(VisiteDto {
            id,
            salarie_id: s.salarie_id,
            matricule: m,
            motif: s.motif.clone(),
            etat: "a_demander".into(),
            demandee_le: None,
            prevue_le: s.prevue_le,
            realisee_le: None,
            avis: "sans_avis".into(),
        })
    }

    /// Visites, éventuellement filtrées par état (`rh.sst.gerer`) : la liste à transmettre au service de santé au travail
    /// (matricule, motif, date prévue ; aucune donnée médicale).
    pub async fn rh_visites_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Option<&str>,
    ) -> Result<Vec<VisiteDto>, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneVisite> = sqlx::query_as(&format!(
            "{SELECT_VISITE} WHERE v.etablissement_id = $1 AND ($2::text IS NULL OR v.etat = $2) \
             ORDER BY v.prevue_le NULLS LAST, v.cree_le, v.id"
        ))
        .bind(etab)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    /// La demande est partie au service de santé au travail (`a_demander` → `demandee`).
    pub async fn rh_visite_demandee_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &VisiteDemandeeBody,
    ) -> Result<(), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, salarie) = visite_verrouillee(&mut tx, etab, id).await?;
        if est_soi(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "a_demander" {
            return Err(conflit("cette visite n'est plus à demander"));
        }
        sqlx::query(
            "UPDATE ent_rh_visite SET etat = 'demandee', demandee_le = $3, prevue_le = COALESCE($4, prevue_le) \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(s.demandee_le)
        .bind(s.prevue_le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_visite_demandee",
            Some(salarie),
            Some(id),
            None,
            Utc::now(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Enregistre l'avis d'une visite réalisée (`rh.sst.gerer`) : un code, sans motif. Définitif.
    pub async fn rh_enregistrer_avis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &EnregistrerAvisBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        if !AVIS_RENDUS.contains(&s.avis.as_str()) {
            return Err(refus("avis : apte, apte_amenagements ou inapte"));
        }
        if s.realisee_le > jour {
            return Err(refus("une visite ne peut pas être réalisée dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, salarie) = visite_verrouillee(&mut tx, etab, id).await?;
        if est_soi(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "demandee" {
            return Err(conflit(
                "l'avis ne s'enregistre que sur une visite demandée",
            ));
        }
        sqlx::query(
            "UPDATE ent_rh_visite SET etat = 'realisee', realisee_le = $3, avis = $4, avis_saisi_par_user_id = $5, avis_saisi_le = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(s.realisee_le)
        .bind(&s.avis)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_visite_avis",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Annule une visite pas encore réalisée (`rh.sst.gerer`) : départ du salarié, doublon.
    pub async fn rh_annuler_visite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, salarie) = visite_verrouillee(&mut tx, etab, id).await?;
        if est_soi(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "a_demander" && etat != "demandee" {
            return Err(conflit("cette visite est réalisée ou déjà annulée"));
        }
        // La contrainte de schéma interdit une date de demande sur « à demander » seulement : « annulée » la garde.
        sqlx::query(
            "UPDATE ent_rh_visite SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_visite_annulee",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Salariés à choisir dans les formulaires de santé et sécurité (`rh.sst.gerer`) : matricule et nom, rien d'autre.
    pub async fn rh_sst_salaries_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<SalarieChoixDto>, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        self.rh_salaries_choix(etab).await
    }

    /// Liste minimale des salariés ; les droits sont contrôlés par l'appelant.
    pub(crate) async fn rh_salaries_choix(
        &self,
        etab: Uuid,
    ) -> Result<Vec<SalarieChoixDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(concat!(
            "SELECT s.id, s.matricule, ",
            sql_nom_salarie!(),
            " AS nom FROM ent_rh_salarie s WHERE s.etablissement_id = $1 ORDER BY s.matricule, s.id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, matricule, nom)| SalarieChoixDto { id, matricule, nom })
            .collect())
    }

    // ───────────────────────── Aménagements de poste ─────────────────────────

    /// Décrit un aménagement de poste (`rh.sst.gerer`) : texte fonctionnel, rattaché à une visite qui a conclu à « apte avec aménagements ».
    pub async fn rh_decrire_amenagement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &DecrireAmenagementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AmenagementDto, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let texte = texte_borne(
            &s.description_fonctionnelle,
            3,
            300,
            "description de 3 à 300 caractères",
        )?;
        sans_motif_medical(&texte)?;
        if s.au.is_some_and(|au| au < s.du) {
            return Err(refus("la fin précède le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        cible(&mut tx, etab, s.salarie_id, actor).await?;
        if let Some(v) = s.visite_id {
            let ok: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT salarie_id, avis FROM ent_rh_visite WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(v)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match ok {
                None => return Err(introuvable()),
                Some((sal, avis)) => {
                    if sal != s.salarie_id {
                        return Err(refus("cette visite concerne un autre salarié"));
                    }
                    if avis != "apte_amenagements" {
                        return Err(refus(
                            "la visite n'a pas conclu à « apte avec aménagements »",
                        ));
                    }
                }
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_amenagement (id, etablissement_id, salarie_id, visite_id, description_fonctionnelle, du, au, decide_par_user_id, decide_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(s.visite_id)
        .bind(&texte)
        .bind(s.du)
        .bind(s.au)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_amenagement_decrit",
            Some(s.salarie_id),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AmenagementDto {
            id,
            description_fonctionnelle: texte,
            du: s.du,
            au: s.au,
        })
    }

    /// Aménagements en vigueur au `jour` pour un salarié (`rh.dossier.lire` ou `rh.sst.gerer`) : description et dates,
    /// jamais la visite ni l'avis (un responsable n'a pas à les connaître).
    pub async fn rh_amenagements_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<AmenagementDto>, EntDbError> {
        if self.sst_exiger(etab, actor, role).await.is_err() {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = amenagements_en_vigueur(&mut tx, etab, salarie, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// « Mes aménagements » : le salarié lit les siens, sans identifiant (§22.2).
    pub async fn rh_mes_amenagements_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<AmenagementDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let salarie: Option<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_rh_salarie s \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE s.etablissement_id = $1 AND p.user_id = $2 ORDER BY s.cree_le LIMIT 1",
        )
        .bind(etab)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(salarie) = salarie else {
            return Err(introuvable());
        };
        let l = amenagements_en_vigueur(&mut tx, etab, salarie, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    // ───────────────────────── Accidents du travail ─────────────────────────

    /// Déclare un accident du travail (`rh.sst.gerer`) : le fait, sans description médicale. Calcule l'échéance de déclaration
    /// et, avec arrêt, celle du signalement DSN (J+5).
    pub async fn rh_declarer_accident_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &DeclarerAccidentBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<AccidentDto, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        if !LIEUX_ACCIDENT.contains(&s.lieu.as_str()) {
            return Err(refus("lieu : etablissement, trajet, mission ou autre"));
        }
        if s.survenu_le > jour {
            return Err(refus("un accident ne peut pas survenir dans le futur"));
        }
        if s.benin && s.arret_travail {
            return Err(refus("un accident avec arrêt n'est pas bénin"));
        }
        let due = deux_jours_ouvrables(s.survenu_le).ok_or_else(|| refus("date invalide"))?;
        let dsn_du = if s.arret_travail {
            vers_date(s.survenu_le)
                .map(ent_dsn::delai_signalement)
                .and_then(vers_chrono)
        } else {
            None
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let m = cible(&mut tx, etab, s.salarie_id, actor).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_accident (id, etablissement_id, salarie_id, survenu_le, lieu, benin, arret_travail, declaration_due_le, \
                signalement_dsn_du_le, cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(s.survenu_le)
        .bind(&s.lieu)
        .bind(s.benin)
        .bind(s.arret_travail)
        .bind(due)
        .bind(dsn_du)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_accident_declare",
            Some(s.salarie_id),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AccidentDto {
            id,
            salarie_id: s.salarie_id,
            matricule: m,
            survenu_le: s.survenu_le,
            lieu: s.lieu.clone(),
            benin: s.benin,
            arret_travail: s.arret_travail,
            declaration_due_le: due,
            declaree_le: None,
            signalement_dsn_du_le: dsn_du,
            signalement_dsn_fait_le: None,
        })
    }

    /// Accidents (`rh.sst.gerer`) ; `a_traiter` ne garde que ceux dont la déclaration ou le signalement DSN reste à faire
    /// (les accidents bénins, au registre, n'ont ni l'une ni l'autre à rendre à la caisse).
    pub async fn rh_accidents_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a_traiter: bool,
    ) -> Result<Vec<AccidentDto>, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneAccident> = sqlx::query_as(&format!(
            "{SELECT_ACCIDENT} WHERE a.etablissement_id = $1 AND (NOT $2 OR (NOT a.benin AND a.declaree_le IS NULL) \
               OR (a.signalement_dsn_du_le IS NOT NULL AND a.signalement_dsn_fait_le IS NULL)) \
             ORDER BY a.survenu_le DESC, a.id"
        ))
        .bind(etab)
        .bind(a_traiter)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    /// Date de la déclaration à la caisse (`rh.sst.gerer`), une seule fois.
    pub async fn rh_accident_declare_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &DateActeBody,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.accident_date(etab, actor, role, id, s.le, jour, false)
            .await
    }

    /// Date du signalement DSN de l'accident avec arrêt (`rh.sst.gerer`), une seule fois.
    pub async fn rh_accident_signale_dsn_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &DateActeBody,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.accident_date(etab, actor, role, id, s.le, jour, true)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn accident_date(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        le: NaiveDate,
        jour: NaiveDate,
        dsn: bool,
    ) -> Result<(), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        if le > jour {
            return Err(refus("la date ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, NaiveDate, Option<NaiveDate>, Option<NaiveDate>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT salarie_id, survenu_le, declaree_le, signalement_dsn_du_le, signalement_dsn_fait_le FROM ent_rh_accident \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((salarie, survenu, declaree, dsn_du, dsn_fait)) = l else {
            return Err(introuvable());
        };
        if est_soi(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if le < survenu {
            return Err(refus("la date précède l'accident"));
        }
        if dsn {
            if dsn_du.is_none() {
                return Err(refus("pas de signalement DSN pour cet accident (sans arrêt, ou bénin)"));
            }
            if dsn_fait.is_some() {
                return Err(conflit("signalement déjà enregistré"));
            }
            sqlx::query("UPDATE ent_rh_accident SET signalement_dsn_fait_le = $3 WHERE etablissement_id = $1 AND id = $2")
        } else {
            if declaree.is_some() {
                return Err(conflit("déclaration déjà enregistrée"));
            }
            sqlx::query("UPDATE ent_rh_accident SET declaree_le = $3 WHERE etablissement_id = $1 AND id = $2")
        }
        .bind(etab)
        .bind(id)
        .bind(le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            if dsn {
                "sst_accident_dsn"
            } else {
                "sst_accident_caisse"
            },
            Some(salarie),
            Some(id),
            None,
            Utc::now(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────────────────── DUERP et plan de prévention ─────────────────────────

    /// Nouvelle version du DUERP (`rh.sst.gerer`) : numérotée, en ajout seul, conservée 40 ans.
    pub async fn rh_nouvelle_version_duerp_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &NouvelleVersionDuerpBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DuerpVersionDto, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let conserve = vers_date(s.date_effet)
            .map(|d| d.ajouter_mois(480))
            .and_then(vers_chrono)
            .ok_or_else(|| refus("date invalide"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 7))")
            .bind(format!("{etab}:rh_duerp"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (numero, derniere): (i32, Option<NaiveDate>) = sqlx::query_as(
            "SELECT COALESCE(MAX(numero), 0) + 1, MAX(date_effet) FROM ent_rh_duerp_version WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if derniere.is_some_and(|d| s.date_effet < d) {
            return Err(refus(
                "la date d'effet précède celle de la version en vigueur",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_duerp_version (id, etablissement_id, numero, date_effet, document_id, conserve_jusqu_au, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(s.date_effet)
        .bind(s.document_id)
        .bind(conserve)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => refus("document inconnu"),
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_duerp_version",
            None,
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DuerpVersionDto {
            id,
            numero,
            date_effet: s.date_effet,
            document_id: s.document_id,
            cse_consulte_le: None,
            conserve_jusqu_au: conserve,
        })
    }

    /// Versions du DUERP, de la plus récente à la plus ancienne (`rh.sst.gerer`).
    pub async fn rh_versions_duerp_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DuerpVersionDto>, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, i32, NaiveDate, Uuid, Option<NaiveDate>, NaiveDate)> = sqlx::query_as(
            "SELECT id, numero, date_effet, document_id, cse_consulte_le, conserve_jusqu_au FROM ent_rh_duerp_version \
              WHERE etablissement_id = $1 ORDER BY numero DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, numero, date_effet, document_id, cse_consulte_le, conserve_jusqu_au)| {
                    DuerpVersionDto {
                        id,
                        numero,
                        date_effet,
                        document_id,
                        cse_consulte_le,
                        conserve_jusqu_au,
                    }
                },
            )
            .collect())
    }

    /// Date de consultation du CSE sur une version (`rh.sst.gerer`), une seule fois.
    pub async fn rh_duerp_consulte_cse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &DateActeBody,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        if s.le > jour {
            return Err(refus("la date ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rh_duerp_version SET cse_consulte_le = $3 WHERE etablissement_id = $1 AND id = $2 AND cse_consulte_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(s.le)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_rh_duerp_version WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            return Err(if existe {
                conflit("consultation déjà enregistrée")
            } else {
                introuvable()
            });
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_duerp_cse",
            None,
            Some(id),
            None,
            Utc::now(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ajoute une action de prévention au plan d'une version du DUERP (`rh.sst.gerer`).
    pub async fn rh_ajouter_action_prevention_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        version: Uuid,
        s: &AjouterActionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ActionPreventionDto, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let libelle = texte_borne(&s.libelle, 3, 200, "libellé de 3 à 200 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_prevention_action (id, etablissement_id, duerp_version_id, libelle, echeance_le, cree_par_user_id, cree_le, modifie_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(version)
        .bind(&libelle)
        .bind(s.echeance_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => introuvable(),
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_action_ajoutee",
            None,
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ActionPreventionDto {
            id,
            duerp_version_id: version,
            libelle,
            echeance_le: s.echeance_le,
            etat: "a_faire".into(),
            faite_le: None,
        })
    }

    /// Change l'état d'une action de prévention (`rh.sst.gerer`) ; « faite » date du `jour`. Une action faite ou abandonnée est close.
    pub async fn rh_etat_action_prevention_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &EtatActionBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        if !ETATS_ACTION.contains(&s.etat.as_str()) {
            return Err(refus("état inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actuel: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_rh_prevention_action WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(actuel) = actuel else {
            return Err(introuvable());
        };
        if actuel == "faite" || actuel == "abandonnee" {
            return Err(conflit("cette action est close"));
        }
        sqlx::query(
            "UPDATE ent_rh_prevention_action SET etat = $3, faite_le = CASE WHEN $3 = 'faite' THEN $4 ELSE NULL END, modifie_le = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&s.etat)
        .bind(jour)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_action_etat",
            None,
            Some(id),
            Some(&s.etat),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Plan d'actions de prévention d'une version (`rh.sst.gerer`), ouvertes d'abord.
    pub async fn rh_actions_prevention_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        version: Uuid,
    ) -> Result<Vec<ActionPreventionDto>, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, Option<NaiveDate>, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, duerp_version_id, libelle, echeance_le, etat, faite_le FROM ent_rh_prevention_action \
              WHERE etablissement_id = $1 AND duerp_version_id = $2 \
              ORDER BY (etat IN ('faite', 'abandonnee')), echeance_le NULLS LAST, cree_le, id",
        )
        .bind(etab)
        .bind(version)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, duerp_version_id, libelle, echeance_le, etat, faite_le)| {
                    ActionPreventionDto {
                        id,
                        duerp_version_id,
                        libelle,
                        echeance_le,
                        etat,
                        faite_le,
                    }
                },
            )
            .collect())
    }

    /// Nouvelle version du DUERP avec son fichier (`rh.sst.gerer`) : document du socle 7 (domaine « rh », sujet =
    /// l'établissement), type contrôlé par signature binaire, version numérotée comme `rh_nouvelle_version_duerp_a`.
    #[allow(clippy::too_many_arguments)]
    pub async fn rh_televerser_duerp_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        date_effet: NaiveDate,
        fichier: crate::cahier::FichierDepot,
        maintenant: DateTime<Utc>,
    ) -> Result<DuerpVersionDto, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let valide = self
            .politique_fichiers()
            .valider(
                UsageFichier::Document,
                &fichier.nom,
                Some(&fichier.mime_type),
                &fichier.contenu,
            )
            .map_err(EntDbError::Fichier)?;
        let conserve = vers_date(date_effet)
            .map(|d| d.ajouter_mois(480))
            .and_then(vers_chrono)
            .ok_or_else(|| refus("date invalide"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 7))")
            .bind(format!("{etab}:rh_duerp"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (numero, derniere): (i32, Option<NaiveDate>) = sqlx::query_as(
            "SELECT COALESCE(MAX(numero), 0) + 1, MAX(date_effet) FROM ent_rh_duerp_version WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if derniere.is_some_and(|d| date_effet < d) {
            return Err(refus(
                "la date d'effet précède celle de la version en vigueur",
            ));
        }
        let entite = crate::documents_repo::assurer_entite_etablissement(&mut tx, etab).await?;
        let document = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, "duerp", document, valide.extension);
        sqlx::query(
            "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, \
                    origine, sensibilite, domaine, titre, titre_neutre, etat, verification_publique, version_courante, \
                    categorie_conservation, cree_le, cree_par, maj_le) \
             VALUES ($1, $2, 'rh.piece', $3, 'etablissement', $2, 'depose', 'C2', 'rh', $4, 'Document unique', 'depose', \
                    'aucune', 1, 'dossier_rh', $5, $6, $5)",
        )
        .bind(document)
        .bind(etab)
        .bind(entite)
        .bind(format!("Document unique, version {numero}"))
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let info = self.objet_put(&cle, &fichier.contenu).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(valide.mime)).await?;
        sqlx::query(
            "INSERT INTO ent_doc_version (id, etablissement_id, document_id, numero_version, cle_objet, empreinte_sha256, \
                    nb_pages, type_version, emise_par, emise_le) \
             VALUES ($1, $2, $3, 1, $4, $5, 1, 'importee', $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(document)
        .bind(&cle)
        .bind(&info.sha256)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_duerp_version (id, etablissement_id, numero, date_effet, document_id, conserve_jusqu_au, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(date_effet)
        .bind(document)
        .bind(conserve)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_duerp_version",
            None,
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DuerpVersionDto {
            id,
            numero,
            date_effet,
            document_id: document,
            cse_consulte_le: None,
            conserve_jusqu_au: conserve,
        })
    }

    /// Le fichier d'une version du DUERP (`rh.sst.gerer`) : (extension, octets).
    pub async fn rh_fichier_duerp_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cle: Option<String> = sqlx::query_scalar(
            "SELECT v.cle_objet FROM ent_rh_duerp_version d \
               JOIN ent_doc_version v ON v.etablissement_id = d.etablissement_id AND v.document_id = d.document_id \
              WHERE d.etablissement_id = $1 AND d.id = $2 ORDER BY v.numero_version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let cle = cle.ok_or_else(introuvable)?;
        let extension = cle.rsplit('.').next().unwrap_or("bin").to_string();
        Ok((extension, self.objet_get(&cle).await?))
    }

    // ───────────────────────── Équipements de protection et affichages ─────────────────────────

    /// Trace la remise d'un équipement de protection (`rh.sst.gerer`).
    pub async fn rh_remettre_epi_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &RemettreEpiBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<EpiDto, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let designation = texte_borne(&s.designation, 2, 120, "désignation de 2 à 120 caractères")?;
        if s.remis_le > jour {
            return Err(refus("la remise ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        cible(&mut tx, etab, s.salarie_id, actor).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_epi_remise (id, etablissement_id, salarie_id, designation, remis_le, remis_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(&designation)
        .bind(s.remis_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_epi_remis",
            Some(s.salarie_id),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(EpiDto {
            id,
            salarie_id: s.salarie_id,
            designation,
            remis_le: s.remis_le,
            restitue_le: None,
        })
    }

    /// Restitution d'un équipement (`rh.sst.gerer`), une seule fois.
    pub async fn rh_restituer_epi_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &DateActeBody,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        if s.le > jour {
            return Err(refus("la date ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT salarie_id, remis_le, restitue_le FROM ent_rh_epi_remise WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((salarie, remis, restitue)) = l else {
            return Err(introuvable());
        };
        if est_soi(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if restitue.is_some() {
            return Err(conflit("déjà restitué"));
        }
        if s.le < remis {
            return Err(refus("la restitution précède la remise"));
        }
        sqlx::query(
            "UPDATE ent_rh_epi_remise SET restitue_le = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(s.le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_epi_restitue",
            Some(salarie),
            Some(id),
            None,
            Utc::now(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Équipements remis à un salarié, les plus récents d'abord (`rh.sst.gerer`).
    pub async fn rh_epi_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<EpiDto>, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, salarie_id, designation, remis_le, restitue_le FROM ent_rh_epi_remise \
              WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY remis_le DESC, id",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, salarie_id, designation, remis_le, restitue_le)| EpiDto {
                    id,
                    salarie_id,
                    designation,
                    remis_le,
                    restitue_le,
                },
            )
            .collect())
    }

    /// Enregistre un contrôle d'affichage obligatoire (`rh.sst.gerer`) ; une note est obligatoire si le contrôle n'est pas conforme.
    pub async fn rh_controler_affichage_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ControlerAffichageBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        if !AFFICHAGES.contains(&s.code.as_str()) {
            return Err(refus("affichage inconnu"));
        }
        if s.verifie_le > jour {
            return Err(refus("la vérification ne peut pas être dans le futur"));
        }
        let note = match s.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => Some(texte_borne(n, 3, 200, "note de 3 à 200 caractères")?),
            None => None,
        };
        if !s.conforme && note.is_none() {
            return Err(refus(
                "une note est obligatoire quand l'affichage n'est pas conforme",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_affichage_controle (id, etablissement_id, code, verifie_le, conforme, note, verifie_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&s.code)
        .bind(s.verifie_le)
        .bind(s.conforme)
        .bind(note)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "sst_affichage_controle",
            None,
            None,
            Some(&s.code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Liste de contrôle (RHP-210) : tous les affichages, avec leur dernier contrôle (`rh.sst.gerer`) ; jamais contrôlé = date absente.
    pub async fn rh_affichages_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<AffichageEtatDto>, EntDbError> {
        self.sst_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, NaiveDate, bool, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT ON (code) code, verifie_le, conforme, note FROM ent_rh_affichage_controle \
              WHERE etablissement_id = $1 ORDER BY code, verifie_le DESC, cree_le DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AFFICHAGES
            .iter()
            .map(|code| match l.iter().find(|x| x.0 == *code) {
                Some((_, le, conforme, note)) => AffichageEtatDto {
                    code: (*code).into(),
                    verifie_le: Some(*le),
                    conforme: Some(*conforme),
                    note: note.clone(),
                },
                None => AffichageEtatDto {
                    code: (*code).into(),
                    verifie_le: None,
                    conforme: None,
                    note: None,
                },
            })
            .collect())
    }
}

async fn visite_verrouillee(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(String, Uuid), EntDbError> {
    sqlx::query_as("SELECT etat, salarie_id FROM ent_rh_visite WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn amenagements_en_vigueur(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    jour: NaiveDate,
) -> Result<Vec<AmenagementDto>, EntDbError> {
    let l: Vec<(Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT id, description_fonctionnelle, du, au FROM ent_rh_amenagement \
          WHERE etablissement_id = $1 AND salarie_id = $2 AND du <= $3 AND (au IS NULL OR au >= $3) ORDER BY du, id",
    )
    .bind(etab)
    .bind(salarie)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, description_fonctionnelle, du, au)| AmenagementDto {
            id,
            description_fonctionnelle,
            du,
            au,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn garde_fou_medical() {
        assert!(sans_motif_medical("Pas de port de charges de plus de 5 kg").is_ok());
        assert!(sans_motif_medical("Poste assis, pause toutes les deux heures").is_ok());
        assert!(sans_motif_medical("Suite à sa DÉPRESSION").is_err());
        assert!(sans_motif_medical("diagnostic posé par le médecin").is_err());
    }

    #[test]
    fn declaration_sous_deux_jours_ouvrables() {
        // Un mercredi : le vendredi. Un jeudi : le samedi (RH49). Un vendredi : le lundi (dimanche exclu).
        assert_eq!(deux_jours_ouvrables(d(2026, 12, 9)), Some(d(2026, 12, 11)));
        assert_eq!(deux_jours_ouvrables(d(2026, 12, 10)), Some(d(2026, 12, 12)));
        let v = deux_jours_ouvrables(d(2026, 12, 11)).unwrap();
        assert!(v > d(2026, 12, 12) && v <= d(2026, 12, 15));
        assert_eq!(v, d(2026, 12, 14));
        // Le mercredi 23 décembre : jeudi 24, puis samedi 26 (Noël, vendredi, exclu).
        assert_eq!(deux_jours_ouvrables(d(2026, 12, 23)), Some(d(2026, 12, 26)));
    }

    #[test]
    fn textes_bornes() {
        assert!(texte_borne("  ab  ", 3, 10, "x").is_err());
        assert_eq!(texte_borne("  abc ", 3, 10, "x").unwrap(), "abc");
        assert!(texte_borne("a\u{7}bc", 3, 10, "x").is_err());
    }
}
