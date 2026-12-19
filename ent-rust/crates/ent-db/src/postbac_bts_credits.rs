//! Socle 51, lot PBA3-b : **BTS** — crédits par épreuve, attestation descriptive (PDF), contrôle des stages, pondération 1,25,
//! tableau de bord et page « Mon BTS ». Conception : `LOTS_POSTBAC_PBA3_CONCEPTION.md` §5.4 à 5.6 et §6 ; tables de la migration 3023
//! (aucune migration nouvelle).
//!
//! * Les crédits sont **toujours ceux du référentiel** (jamais saisis) ; ils ne sont jamais attribués automatiquement : la proposition
//!   vient d'un bénéfice valide, une unité validée se décide **avec la pièce du relevé officiel**, le diplôme avec sa pièce (R-PBA24).
//! * Une note de CCF ne propose jamais un crédit : avant le jury elle est provisoire et confidentielle (S-5106). Aucune note n'est lue ici.
//! * Le journal des crédits est en ajout seul (versions) ; l'attestation est figée, remplaçable (l'ancienne reste).
//! * La pondération 1,25 est un **contrôle en lecture** : aucune écriture, aucun envoi vers la paie (BTS-R13).
//! * Toutes les dates de contrôle sont des **paramètres** (règle 33) : jamais l'horloge de la machine dans une règle.
//!
//! Droits : `postbac.credits` (crédits, attestation), `postbac.bts` (stages, pondération, tableau). La lecture d'une attestation est
//! ouverte à l'étudiant lui-même et, s'il est mineur, à ses responsables légaux (R-PBA4) ; le serveur juge, un tiers reçoit « introuvable ».

use crate::internat_nuit::{conflit, db, refus};
use crate::postbac_bts::{erreur_bts, lire_modes, ModeVue};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc, Weekday};
use domain_eleve::bts as regles;
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_object::ObjectStore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::Row;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

// ───────────────────────────── Vues et commandes ─────────────────────────────

/// Une épreuve du référentiel avec l'état des crédits d'un étudiant.
#[derive(Debug, Clone, Serialize)]
pub struct CreditVue {
    pub epreuve_id: Uuid,
    pub code: String,
    pub unite_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub credits: i16,
    pub facultative: bool,
    /// `None` : aucune décision. `Some(true)` : acquis. `Some(false)` : retiré (avec motif).
    pub acquis: Option<bool>,
    pub fondement: Option<String>,
    pub version: Option<i32>,
    pub motif: Option<String>,
    pub decide_le: Option<DateTime<Utc>>,
    /// Un bénéfice valide existe : le crédit est **proposé** (jamais appliqué seul).
    pub propose: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreditsEleveVue {
    pub eleve_id: Uuid,
    pub referentiel_id: Uuid,
    pub lignes: Vec<CreditVue>,
    pub total_acquis: i32,
    pub total_possible: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionCredit {
    pub epreuve_id: Uuid,
    pub acquis: bool,
    /// `unite_validee` (pièce obligatoire), `benefice` (bénéfice valide obligatoire) ou `retrait` (motif obligatoire).
    pub fondement: String,
    pub preuve_objet_id: Option<Uuid>,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttestationVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub referentiel_id: Uuid,
    pub total_credits: i16,
    pub conseil_consulte_le: NaiveDate,
    pub delivree_le: DateTime<Utc>,
    pub remplace_id: Option<Uuid>,
    pub remplacee: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StageControleVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub voie: String,
    pub statut: Option<String>,
    pub jours_planifies: i32,
    pub jours_min: i32,
    pub semaines_min: i32,
    pub plus_longue_periode_jours: i32,
    /// `sous_le_minimum`, `gratification`, `plafond` ou `sans_objet` (apprenti : la période en entreprise en tient lieu).
    pub alertes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PonderationLigne {
    pub agent_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub heures_dixiemes: i64,
    pub ponderees_dixiemes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PonderationVue {
    pub annee_id: Uuid,
    pub coefficient_centiemes: i64,
    pub source: &'static str,
    pub lignes: Vec<PonderationLigne>,
    pub total_dixiemes: i64,
    pub total_ponderees_dixiemes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TuileBts {
    pub code: &'static str,
    pub libelle: &'static str,
    pub nombre: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonBtsVue {
    pub eleve_id: Uuid,
    pub candidatures: Vec<MonBtsCandidature>,
    pub benefices: Vec<MonBtsBenefice>,
    pub attestations: Vec<AttestationVue>,
    pub stages: Vec<MonBtsStage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonBtsCandidature {
    pub candidat_id: Uuid,
    pub referentiel_id: Uuid,
    pub specialite_code: String,
    pub libelle: String,
    pub session: i16,
    pub voie: String,
    pub forme: String,
    pub modes: Vec<ModeVue>,
    /// Dates des situations de CCF à venir : **jamais** une note avant le jury (S-5106).
    pub ccf_a_venir: Vec<MonBtsCcf>,
    pub credits: Vec<CreditVue>,
    pub total_credits: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonBtsCcf {
    pub epreuve_code: String,
    pub libelle: String,
    pub prevue_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonBtsBenefice {
    pub epreuve_code: String,
    pub valable_jusqu_session: i16,
    pub renonce: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonBtsStage {
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

/// Nombre de jours ouvrés (lundi au vendredi) d'un intervalle inclusif : un « jour de stage » est un jour de 7 heures.
pub fn jours_ouvres(du: NaiveDate, au: NaiveDate) -> i32 {
    let mut n = 0;
    let mut j = du;
    while j <= au {
        if !matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
            n += 1;
        }
        match j.succ_opt() {
            Some(s) => j = s,
            None => break,
        }
    }
    n
}

fn libelle_alerte(a: &regles::AlerteStage) -> &'static str {
    match a {
        regles::AlerteStage::SousLeMinimum => "sous_le_minimum",
        regles::AlerteStage::Gratification => "gratification",
        regles::AlerteStage::Plafond => "plafond",
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ───────────────────────────── Lecture des crédits ─────────────────────────────

/// Les épreuves du référentiel avec la dernière décision de l'étudiant et, le cas échéant, la proposition fondée sur un bénéfice valide.
async fn lire_credits_tx(conn: &mut sqlx::PgConnection, etab: Uuid, eleve: Uuid, referentiel: Uuid) -> Result<Vec<CreditVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT e.id, e.code, e.unite_code, e.libelle, (e.coefficient * 100)::int4 AS coef_c, e.credits, e.facultative,
                c.acquis, c.fondement, c.version, c.motif, c.decide_le,
                (b.ok IS NOT NULL) AS propose
           FROM ent_bts_epreuve e
           JOIN ent_bts_referentiel r ON r.etablissement_id = e.etablissement_id AND r.id = e.referentiel_id
           LEFT JOIN LATERAL (
                SELECT x.acquis, x.fondement, x.version, x.motif, x.decide_le FROM ent_bts_credit x
                 WHERE x.etablissement_id = e.etablissement_id AND x.eleve_id = $2 AND x.epreuve_id = e.id
                 ORDER BY x.version DESC LIMIT 1) c ON true
           LEFT JOIN LATERAL (
                SELECT 1 AS ok FROM ent_bts_benefice b
                 WHERE b.etablissement_id = e.etablissement_id AND b.eleve_id = $2 AND b.specialite_code = r.specialite_code
                   AND b.epreuve_code = e.code AND b.renonce_le IS NULL
                   AND b.valable_jusqu_session >= COALESCE(
                        (SELECT MAX(k.session) FROM ent_bts_candidat k
                          WHERE k.etablissement_id = e.etablissement_id AND k.eleve_id = $2 AND k.referentiel_id = e.referentiel_id),
                        r.premiere_session)
                 LIMIT 1) b ON true
          WHERE e.etablissement_id = $1 AND e.referentiel_id = $3
          ORDER BY e.ordre, e.code",
    )
    .bind(etab)
    .bind(eleve)
    .bind(referentiel)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| CreditVue {
            epreuve_id: r.get("id"),
            code: r.get("code"),
            unite_code: r.get("unite_code"),
            libelle: r.get("libelle"),
            coefficient_centiemes: r.get("coef_c"),
            credits: r.get("credits"),
            facultative: r.get("facultative"),
            acquis: r.get("acquis"),
            fondement: r.get("fondement"),
            version: r.get("version"),
            motif: r.get("motif"),
            decide_le: r.get("decide_le"),
            propose: r.get::<bool, _>("propose") && !r.get::<bool, _>("facultative"),
        })
        .collect())
}

fn totaux(lignes: &[CreditVue]) -> (i32, i32) {
    let acquis = lignes.iter().filter(|l| l.acquis == Some(true) && !l.facultative).map(|l| l.credits as i32).sum();
    let possible = lignes.iter().filter(|l| !l.facultative).map(|l| l.credits as i32).sum();
    (acquis, possible)
}

impl PgEnt {
    async fn credits_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, Action::PostbacCredits).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn bts_coordination_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, Action::PostbacBts).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// L'étudiant est candidat actif (une session au moins) de cette spécialité : sans cela aucun crédit ne s'écrit.
    async fn bts_candidat_exister(&self, conn: &mut sqlx::PgConnection, etab: Uuid, eleve: Uuid, referentiel: Uuid) -> Result<(), EntDbError> {
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_bts_candidat WHERE etablissement_id = $1 AND eleve_id = $2 AND referentiel_id = $3 AND etat = 'actif')",
        )
        .bind(etab)
        .bind(eleve)
        .bind(referentiel)
        .fetch_one(conn)
        .await
        .map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(refus("cet étudiant n'est pas candidat de cette spécialité"))
        }
    }

    // ───────────── Crédits (PBA-111) ─────────────

    /// Lecture : l'état des crédits d'un étudiant pour une spécialité, avec les propositions (bénéfices valides).
    pub async fn bts_credits(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, referentiel: Uuid) -> Result<CreditsEleveVue, EntDbError> {
        self.credits_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = lire_credits_tx(&mut tx, etab, eleve, referentiel).await?;
        tx.commit().await.map_err(db)?;
        if lignes.is_empty() {
            return Err(introuvable());
        }
        let (total_acquis, total_possible) = totaux(&lignes);
        Ok(CreditsEleveVue { eleve_id: eleve, referentiel_id: referentiel, lignes, total_acquis, total_possible })
    }

    /// Décision humaine sur une ou plusieurs épreuves. La valeur des crédits est copiée du référentiel, jamais saisie.
    /// Une épreuve facultative ne porte rien. Un retrait exige un motif et une décision acquise antérieure. Idempotent : une épreuve
    /// déjà acquise n'est pas réécrite.
    pub async fn bts_credits_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        referentiel: Uuid,
        decisions: &[DecisionCredit],
    ) -> Result<usize, EntDbError> {
        self.credits_exiger(etab, acteur, role).await?;
        if decisions.is_empty() {
            return Err(refus("aucune décision"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar("SELECT etat FROM ent_bts_referentiel WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(referentiel)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("brouillon") => return Err(refus("le référentiel n'est pas publié")),
            _ => {}
        }
        self.bts_candidat_exister(&mut tx, etab, eleve, referentiel).await?;
        let etat_actuel = lire_credits_tx(&mut tx, etab, eleve, referentiel).await?;
        let mut ecrits = 0usize;
        for d in decisions {
            let ligne = etat_actuel.iter().find(|l| l.epreuve_id == d.epreuve_id).ok_or_else(|| refus("épreuve d'un autre référentiel"))?;
            if ligne.facultative {
                return Err(refus("une épreuve facultative ne porte aucun crédit"));
            }
            if d.acquis {
                match d.fondement.as_str() {
                    "unite_validee" => {
                        if d.preuve_objet_id.is_none() {
                            return Err(refus("le relevé officiel (pièce) est obligatoire pour une unité validée"));
                        }
                    }
                    "benefice" => {
                        if !ligne.propose {
                            return Err(refus("aucun bénéfice valide pour cette épreuve"));
                        }
                    }
                    "diplome" => return Err(refus("le diplôme s'attribue par l'action dédiée")),
                    _ => return Err(refus("fondement inconnu")),
                }
                if ligne.acquis == Some(true) {
                    continue;
                }
            } else {
                if d.fondement != "retrait" {
                    return Err(refus("un retrait a le fondement « retrait »"));
                }
                let motif = d.motif.as_deref().map(str::trim).unwrap_or("");
                if motif.is_empty() || motif.chars().count() > 300 {
                    return Err(refus("motif obligatoire (300 caractères au plus) pour retirer des crédits"));
                }
                if ligne.acquis != Some(true) {
                    return Err(conflit("aucun crédit acquis à retirer pour cette épreuve"));
                }
            }
            let version = ligne.version.unwrap_or(0) + 1;
            sqlx::query(
                "INSERT INTO ent_bts_credit (id, etablissement_id, eleve_id, referentiel_id, epreuve_id, version, acquis, credits, fondement,
                        preuve_objet_id, motif, decide_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(referentiel)
            .bind(d.epreuve_id)
            .bind(version)
            .bind(d.acquis)
            .bind(if d.acquis { ligne.credits } else { 0 })
            .bind(&d.fondement)
            .bind(d.preuve_objet_id)
            .bind(d.motif.as_deref().map(str::trim).filter(|m| !m.is_empty()))
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
            ecrits += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(ecrits)
    }

    /// Diplôme obtenu : une seule action attribue les crédits de toutes les épreuves obligatoires encore non acquises (fondement
    /// `diplome`), avec le relevé ou la décision du jury en preuve. Retourne le total acquis (120 attendu).
    pub async fn bts_credits_diplome(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, referentiel: Uuid, preuve_objet_id: Uuid) -> Result<i32, EntDbError> {
        self.credits_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar("SELECT etat FROM ent_bts_referentiel WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(referentiel)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("brouillon") => return Err(refus("le référentiel n'est pas publié")),
            _ => {}
        }
        self.bts_candidat_exister(&mut tx, etab, eleve, referentiel).await?;
        let lignes = lire_credits_tx(&mut tx, etab, eleve, referentiel).await?;
        for l in lignes.iter().filter(|l| !l.facultative && l.acquis != Some(true)) {
            sqlx::query(
                "INSERT INTO ent_bts_credit (id, etablissement_id, eleve_id, referentiel_id, epreuve_id, version, acquis, credits, fondement,
                        preuve_objet_id, decide_par)
                 VALUES ($1,$2,$3,$4,$5,$6,true,$7,'diplome',$8,$9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(referentiel)
            .bind(l.epreuve_id)
            .bind(l.version.unwrap_or(0) + 1)
            .bind(l.credits)
            .bind(preuve_objet_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        }
        let apres = lire_credits_tx(&mut tx, etab, eleve, referentiel).await?;
        tx.commit().await.map_err(db)?;
        Ok(totaux(&apres).0)
    }

    // ───────────── Attestation descriptive (PBA-112) ─────────────

    /// Délivre l'attestation descriptive : exige la date de consultation du conseil de classe (jamais dans le futur), fige les lignes
    /// des unités acquises, produit le PDF avec empreinte. Possible pour un étudiant qui quitte la formation en cours de cycle : seules
    /// les unités validées y figurent. Une attestation déjà délivrée n'est jamais modifiée : la nouvelle la remplace.
    pub async fn bts_attestation_delivrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        referentiel: Uuid,
        conseil_consulte_le: NaiveDate,
        conseil_classe_id: Option<Uuid>,
        jour: NaiveDate,
    ) -> Result<AttestationVue, EntDbError> {
        self.credits_exiger(etab, acteur, role).await?;
        if conseil_consulte_le > jour {
            return Err(refus("la date de consultation du conseil de classe ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ref_ligne = sqlx::query("SELECT specialite_code, libelle, arrete_reference, etat FROM ent_bts_referentiel WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(referentiel)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let etat_ref: String = ref_ligne.get("etat");
        if etat_ref == "brouillon" {
            return Err(refus("le référentiel n'est pas publié"));
        }
        let identite = sqlx::query("SELECT nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        self.bts_candidat_exister(&mut tx, etab, eleve, referentiel).await?;
        let lignes = lire_credits_tx(&mut tx, etab, eleve, referentiel).await?;
        let acquises: Vec<&CreditVue> = lignes.iter().filter(|l| l.acquis == Some(true) && !l.facultative).collect();
        if acquises.is_empty() {
            return Err(refus("aucune unité validée : rien à attester"));
        }
        let total: i32 = acquises.iter().map(|l| l.credits as i32).sum();
        let precedente: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_bts_attestation WHERE etablissement_id = $1 AND eleve_id = $2 AND referentiel_id = $3
              ORDER BY delivree_le DESC, id DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(referentiel)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;

        use crate::voyages_pdf::{rendre, Bloc};
        let nom: String = identite.get("nom");
        let prenom: String = identite.get("prenom");
        let mut blocs = vec![
            Bloc::Titre(format!("Attestation descriptive — BTS {}", ref_ligne.get::<String, _>("specialite_code"))),
            Bloc::Paragraphe(format!("Étudiant : {prenom} {nom}")),
            Bloc::Paragraphe(format!("Spécialité : {} (arrêté : {})", ref_ligne.get::<String, _>("libelle"), ref_ligne.get::<String, _>("arrete_reference"))),
            Bloc::Paragraphe(format!(
                "Délivrée le {} par le chef d'établissement, après consultation du conseil de classe du {}.",
                jour.format("%d/%m/%Y"),
                conseil_consulte_le.format("%d/%m/%Y")
            )),
            Bloc::Espace,
            Bloc::SousTitre("Unités validées et crédits".into()),
        ];
        for l in &acquises {
            blocs.push(Bloc::Ligne {
                gauche: format!("{} · {} (coefficient {},{:02})", l.unite_code, l.libelle, l.coefficient_centiemes / 100, l.coefficient_centiemes % 100),
                droite: format!("{} crédits", l.credits),
                gras: false,
            });
        }
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::Ligne { gauche: "Total des crédits attestés".into(), droite: format!("{total} sur {}", regles::CREDITS_DIPLOME), gras: true });
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::Paragraphe(
            "Attestation établie en application des articles D643-33 et D643-34 du code de l'éducation. Elle ne vaut pas diplôme.".into(),
        ));
        let pdf = rendre("ScolIA — attestation descriptive de BTS", &blocs);
        let id = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, "bts-attestations", id, "pdf");
        let info = self.objet_put(&cle, &pdf).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf")).await?;
        let objet_id: Uuid = sqlx::query_scalar("SELECT id FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2")
            .bind(etab)
            .bind(&cle)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_bts_attestation (id, etablissement_id, eleve_id, referentiel_id, conseil_classe_id, conseil_consulte_le,
                    total_credits, objet_id, empreinte, delivree_par, remplace_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(referentiel)
        .bind(conseil_classe_id)
        .bind(conseil_consulte_le)
        .bind(total as i16)
        .bind(objet_id)
        .bind(&info.sha256)
        .bind(acteur)
        .bind(precedente)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        for l in &acquises {
            sqlx::query(
                "INSERT INTO ent_bts_attestation_ligne (id, etablissement_id, attestation_id, epreuve_id, unite_code, libelle, coefficient, credits, fondement)
                 VALUES ($1,$2,$3,$4,$5,$6,$7::numeric / 100,$8,$9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(l.epreuve_id)
            .bind(&l.unite_code)
            .bind(&l.libelle)
            .bind(l.coefficient_centiemes)
            .bind(l.credits)
            .bind(l.fondement.clone().unwrap_or_else(|| "unite_validee".into()))
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        }
        let delivree_le: DateTime<Utc> = sqlx::query_scalar("SELECT delivree_le FROM ent_bts_attestation WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AttestationVue {
            id,
            eleve_id: eleve,
            referentiel_id: referentiel,
            total_credits: total as i16,
            conseil_consulte_le,
            delivree_le,
            remplace_id: precedente,
            remplacee: false,
        })
    }

    /// Droit de lire les attestations d'un étudiant : `postbac.credits`, l'étudiant lui-même, ou, **s'il est mineur à `jour`**, un
    /// responsable légal lié (R-PBA4 : les parents d'un majeur ne voient rien).
    pub(crate) async fn bts_lecture_autorisee(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, jour: NaiveDate) -> Result<bool, EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, Action::PostbacCredits).await? {
            return Ok(true);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lui_meme: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)")
            .bind(etab)
            .bind(acteur)
            .bind(eleve)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let parent_de_mineur: bool = if lui_meme {
            true
        } else {
            sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM ent_eleve_lien_actif l
                      JOIN ent_membership m ON m.user_id = l.user_id AND m.etablissement_id = l.etablissement_id
                      JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
                     WHERE l.etablissement_id = $1 AND l.user_id = $2 AND l.eleve_id = $3 AND m.role = 'parent' AND l.autorite_parentale
                       AND COALESCE(ent_eleve_majorite_le(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut) > $4, false))",
            )
            .bind(etab)
            .bind(acteur)
            .bind(eleve)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?
        };
        tx.commit().await.map_err(db)?;
        Ok(parent_de_mineur)
    }

    pub async fn bts_attestations(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, jour: NaiveDate) -> Result<Vec<AttestationVue>, EntDbError> {
        if !self.bts_lecture_autorisee(etab, acteur, role, eleve, jour).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = attestations_tx(&mut tx, etab, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Le PDF d'une attestation : nom de fichier et octets, empreinte relue (une corruption remonte en erreur, jamais en silence).
    pub async fn bts_attestation_pdf(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, jour: NaiveDate) -> Result<(String, Vec<u8>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT a.eleve_id, a.empreinte, o.cle_objet FROM ent_bts_attestation a
               JOIN ent_objet o ON o.etablissement_id = a.etablissement_id AND o.id = a.objet_id
              WHERE a.etablissement_id = $1 AND a.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        let eleve: Uuid = r.get("eleve_id");
        if !self.bts_lecture_autorisee(etab, acteur, role, eleve, jour).await? {
            return Err(introuvable());
        }
        let cle: String = r.get("cle_objet");
        let octets = self.objet_get(&cle).await?;
        let empreinte: String = r.get("empreinte");
        if hex(&Sha256::digest(&octets)) != empreinte {
            return Err(conflit("l'attestation stockée ne correspond plus à son empreinte"));
        }
        Ok((format!("attestation-bts-{id}.pdf"), octets))
    }

    // ───────────── Stages (PBA-119) : contrôle en lecture ─────────────

    /// Par étudiant d'une classe de BTS à `jour` : jours de stage planifiés (dispositif `stage_sts`, jours ouvrés), exigence du
    /// référentiel pour sa voie et son année, alertes. Le montant de la gratification n'est jamais calculé ici. Un apprenti est « sans objet ».
    /// La durée « chez un même organisme » est approchée par la plus longue période (les conventions arrivent avec le lot ST1 b du socle 39).
    pub async fn bts_stages_controle(&self, etab: Uuid, acteur: Uuid, role: &str, classe_bts: Uuid, jour: NaiveDate) -> Result<Vec<StageControleVue>, EntDbError> {
        self.bts_coordination_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = sqlx::query("SELECT classe_id, annee_id, referentiel_id, annee_formation FROM ent_bts_classe WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(classe_bts)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let (classe, annee, referentiel, annee_formation): (Uuid, Uuid, Uuid, i16) =
            (c.get("classe_id"), c.get("annee_id"), c.get("referentiel_id"), c.get("annee_formation"));
        let eleves = sqlx::query(
            "SELECT DISTINCT e.id, e.nom, e.prenom FROM ent_affectation i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
              WHERE i.etablissement_id = $1 AND i.classe_id = $2 AND i.date_debut <= $3 AND (i.date_fin IS NULL OR i.date_fin >= $3)
              ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(classe)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for e in &eleves {
            let eleve: Uuid = e.get("id");
            let voie: Option<String> = sqlx::query_scalar(
                "SELECT voie FROM ent_bts_candidat WHERE etablissement_id = $1 AND eleve_id = $2 AND referentiel_id = $3 AND etat = 'actif'
                  ORDER BY session DESC LIMIT 1",
            )
            .bind(etab)
            .bind(eleve)
            .bind(referentiel)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let statut = crate::postbac_pba1::statut_au(&mut tx, etab, eleve, jour).await?;
            let voie = voie.unwrap_or_else(|| if statut.as_deref() == Some("apprenti") { "apprentissage".into() } else { "scolaire".into() });
            let sans_objet = statut.as_deref() == Some("apprenti") || voie == "apprentissage";
            let periodes = sqlx::query(
                "SELECT DISTINCT p.id, p.du, p.au FROM ent_stage_periode p JOIN ent_stage_periode_public pp
                    ON pp.etablissement_id = p.etablissement_id AND pp.periode_id = p.id
                  WHERE p.etablissement_id = $1 AND p.annee_id = $2 AND p.dispositif_code = 'stage_sts'
                    AND (pp.classe_id = $3 OR pp.eleve_id = $4)",
            )
            .bind(etab)
            .bind(annee)
            .bind(classe)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let durees: Vec<i32> = periodes.iter().map(|p| jours_ouvres(p.get("du"), p.get("au"))).collect();
            let jours_planifies: i32 = durees.iter().sum();
            let plus_longue = durees.iter().copied().max().unwrap_or(0);
            let semaines_min: i32 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(semaines_min), 0)::int4 FROM ent_bts_stage_exigence
                  WHERE etablissement_id = $1 AND referentiel_id = $2 AND voie = $3 AND (annee_formation IS NULL OR annee_formation = $4)",
            )
            .bind(etab)
            .bind(referentiel)
            .bind(&voie)
            .bind(annee_formation)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let jours_min = semaines_min * 5;
            let alertes: Vec<String> = if sans_objet {
                vec!["sans_objet".into()]
            } else {
                regles::alertes_stage(jours_planifies, plus_longue, jours_min).iter().map(|a| libelle_alerte(a).to_string()).collect()
            };
            sortie.push(StageControleVue {
                eleve_id: eleve,
                nom: e.get("nom"),
                prenom: e.get("prenom"),
                voie,
                statut,
                jours_planifies,
                jours_min,
                semaines_min,
                plus_longue_periode_jours: plus_longue,
                alertes,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    // ───────────── Pondération 1,25 (PBA-121) : affichage seulement ─────────────

    /// Par agent : somme des `heures_hebdo` de ses interventions vivantes (titulaire, co-enseignant, suppléant) à `jour` sur les services
    /// des classes de BTS de l'année ou des groupes sous-publics d'une unité. Un même service est compté **une fois** par agent. Les heures
    /// sont en dixièmes (jamais de flottant). Aucune écriture, aucun lien avec la paie.
    pub async fn bts_ponderation(&self, etab: Uuid, acteur: Uuid, role: &str, annee: Uuid, jour: NaiveDate) -> Result<PonderationVue, EntDbError> {
        self.bts_coordination_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "WITH s AS (
                SELECT i.agent_id, i.service_id, MAX(COALESCE(i.heures_hebdo, 0)) AS h
                  FROM ent_service_intervenant i
                  JOIN ent_service_enseignement se ON se.etablissement_id = i.etablissement_id AND se.id = i.service_id
                 WHERE i.etablissement_id = $1 AND i.annule_le IS NULL AND i.nature IN ('titulaire', 'co_enseignant', 'suppleant')
                   AND i.du <= $3 AND (i.au IS NULL OR i.au >= $3) AND se.annee_id = $2 AND se.etat <> 'annule'
                   AND (se.classe_id IN (SELECT classe_id FROM ent_bts_classe WHERE etablissement_id = $1 AND annee_id = $2)
                        OR se.groupe_id IN (SELECT sp.groupe_id FROM ent_postbac_sous_public sp
                                              JOIN ent_postbac_unite u ON u.etablissement_id = sp.etablissement_id AND u.id = sp.unite_id
                                             WHERE sp.etablissement_id = $1 AND u.nature = 'section_bts'))
                 GROUP BY i.agent_id, i.service_id)
             SELECT s.agent_id, p.nom, p.prenom, ROUND(SUM(s.h) * 10)::int8 AS dix
               FROM s JOIN ent_agent a ON a.etablissement_id = $1 AND a.id = s.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              GROUP BY s.agent_id, p.nom, p.prenom ORDER BY p.nom, p.prenom",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let lignes: Vec<PonderationLigne> = rows
            .iter()
            .map(|r| {
                let dix: i64 = r.get("dix");
                PonderationLigne { agent_id: r.get("agent_id"), nom: r.get("nom"), prenom: r.get("prenom"), heures_dixiemes: dix, ponderees_dixiemes: regles::heures_ponderees_dixiemes(dix) }
            })
            .collect();
        let total_dixiemes = lignes.iter().map(|l| l.heures_dixiemes).sum();
        let total_ponderees_dixiemes = lignes.iter().map(|l| l.ponderees_dixiemes).sum();
        Ok(PonderationVue {
            annee_id: annee,
            coefficient_centiemes: regles::PONDERATION_STS_CENTIEMES,
            source: crate::postbac_ref::PONDERATION_STS_SOURCE,
            lignes,
            total_dixiemes,
            total_ponderees_dixiemes,
        })
    }

    // ───────────── Tableau de bord ─────────────

    pub async fn bts_tableau(&self, etab: Uuid, acteur: Uuid, role: &str, jour: NaiveDate, alerte_habilitation_jours: i32) -> Result<Vec<TuileBts>, EntDbError> {
        self.bts_coordination_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        async fn n(tx: &mut sqlx::PgConnection, sql: &str, etab: Uuid, jour: NaiveDate, j: i32) -> Result<i64, EntDbError> {
            sqlx::query_scalar(sql).bind(etab).bind(jour).bind(j).fetch_one(tx).await.map_err(db)
        }
        let j = alerte_habilitation_jours.clamp(1, 1000);
        let tuiles = vec![
            TuileBts {
                code: "referentiel_brouillon",
                libelle: "Référentiels non publiés",
                nombre: n(&mut tx, "SELECT count(*) FROM ent_bts_referentiel WHERE etablissement_id = $1 AND etat = 'brouillon' AND $2::date IS NOT NULL AND $3::int IS NOT NULL", etab, jour, j).await?,
            },
            TuileBts {
                code: "candidats_sans_mode",
                libelle: "Candidats sans mode d'épreuve",
                nombre: n(
                    &mut tx,
                    "SELECT count(*) FROM ent_bts_candidat c WHERE c.etablissement_id = $1 AND c.etat = 'actif' AND $2::date IS NOT NULL AND $3::int IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM ent_bts_mode m WHERE m.etablissement_id = c.etablissement_id AND m.candidat_id = c.id)",
                    etab,
                    jour,
                    j,
                )
                .await?,
            },
            TuileBts {
                code: "ccf_a_30_jours",
                libelle: "Situations de CCF dans les 30 jours",
                nombre: n(
                    &mut tx,
                    "SELECT count(*) FROM ent_bts_ccf_lien l JOIN ent_exa_ccf_situation s ON s.etablissement_id = l.etablissement_id AND s.id = l.situation_id
                      WHERE l.etablissement_id = $1 AND s.etat = 'prevue' AND s.prevue_le >= $2::date AND s.prevue_le < $2::date + 30 AND $3::int IS NOT NULL",
                    etab,
                    jour,
                    j,
                )
                .await?,
            },
            TuileBts {
                code: "habilitation_expire",
                libelle: "Habilitations qui expirent bientôt",
                nombre: n(
                    &mut tx,
                    "SELECT count(*) FROM ent_bts_habilitation WHERE etablissement_id = $1 AND retire_le IS NULL AND au IS NOT NULL
                        AND au >= $2::date AND au <= $2::date + $3::int",
                    etab,
                    jour,
                    j,
                )
                .await?,
            },
            TuileBts {
                code: "attestations_a_delivrer",
                libelle: "Étudiants avec crédits acquis sans attestation",
                nombre: n(
                    &mut tx,
                    "SELECT count(DISTINCT (c.eleve_id, c.referentiel_id)) FROM ent_bts_credit c
                      WHERE c.etablissement_id = $1 AND c.acquis AND $2::date IS NOT NULL AND $3::int IS NOT NULL
                        AND NOT EXISTS (SELECT 1 FROM ent_bts_attestation a WHERE a.etablissement_id = c.etablissement_id AND a.eleve_id = c.eleve_id
                                           AND a.referentiel_id = c.referentiel_id)",
                    etab,
                    jour,
                    j,
                )
                .await?,
            },
        ];
        tx.commit().await.map_err(db)?;
        Ok(tuiles)
    }

    // ───────────── Mon BTS (étudiant) ─────────────

    /// La page de l'étudiant connecté : spécialité, voie, modes, **dates** des CCF à venir (jamais les notes avant le jury), bénéfices,
    /// crédits décidés, attestations, stages planifiés. Aucun droit requis : le compte doit être celui d'un étudiant. `None` sinon.
    pub async fn bts_moi(&self, etab: Uuid, user: Uuid, maintenant: DateTime<Utc>) -> Result<Option<MonBtsVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let Some(eleve) = eleve else {
            tx.commit().await.map_err(db)?;
            return Ok(None);
        };
        let cands = sqlx::query(
            "SELECT c.id, c.referentiel_id, r.specialite_code, r.libelle, c.session, c.voie, c.forme
               FROM ent_bts_candidat c JOIN ent_bts_referentiel r ON r.etablissement_id = c.etablissement_id AND r.id = c.referentiel_id
              WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.etat = 'actif' ORDER BY c.session DESC",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut candidatures = Vec::new();
        for c in &cands {
            let (candidat, referentiel): (Uuid, Uuid) = (c.get("id"), c.get("referentiel_id"));
            let modes = lire_modes(&mut tx, etab, candidat).await?;
            let ccf = sqlx::query(
                "SELECT e.code, s.libelle, s.prevue_le FROM ent_bts_ccf_lien l
                   JOIN ent_exa_ccf_situation s ON s.etablissement_id = l.etablissement_id AND s.id = l.situation_id
                   JOIN ent_bts_epreuve e ON e.etablissement_id = l.etablissement_id AND e.id = l.epreuve_id
                  WHERE l.etablissement_id = $1 AND e.referentiel_id = $2 AND s.etat = 'prevue' AND s.prevue_le >= $3 ORDER BY s.prevue_le",
            )
            .bind(etab)
            .bind(referentiel)
            .bind(maintenant)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let ccf_a_venir = ccf
                .iter()
                .filter(|r| modes.iter().any(|m| m.epreuve_code == r.get::<String, _>("code") && m.mode == "ccf"))
                .map(|r| MonBtsCcf { epreuve_code: r.get("code"), libelle: r.get("libelle"), prevue_le: r.get("prevue_le") })
                .collect();
            let lignes = lire_credits_tx(&mut tx, etab, eleve, referentiel).await?;
            // L'étudiant ne voit que les décisions prises, jamais une simple proposition.
            let decidees: Vec<CreditVue> = lignes.into_iter().map(|mut l| { l.propose = false; l }).filter(|l| l.acquis.is_some()).collect();
            let total_credits = totaux(&decidees).0;
            candidatures.push(MonBtsCandidature {
                candidat_id: candidat,
                referentiel_id: referentiel,
                specialite_code: c.get("specialite_code"),
                libelle: c.get("libelle"),
                session: c.get("session"),
                voie: c.get("voie"),
                forme: c.get("forme"),
                modes,
                ccf_a_venir,
                credits: decidees,
                total_credits,
            });
        }
        let benefices = sqlx::query("SELECT epreuve_code, valable_jusqu_session, renonce_le FROM ent_bts_benefice WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY saisi_le DESC LIMIT 100")
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .iter()
            .map(|r| MonBtsBenefice { epreuve_code: r.get("epreuve_code"), valable_jusqu_session: r.get("valable_jusqu_session"), renonce: r.get::<Option<DateTime<Utc>>, _>("renonce_le").is_some() })
            .collect();
        let attestations = attestations_tx(&mut tx, etab, eleve).await?;
        let stages = sqlx::query(
            "SELECT DISTINCT p.libelle, p.du, p.au FROM ent_stage_periode p JOIN ent_stage_periode_public pp
                ON pp.etablissement_id = p.etablissement_id AND pp.periode_id = p.id
              WHERE p.etablissement_id = $1 AND p.dispositif_code = 'stage_sts'
                AND (pp.eleve_id = $2 OR pp.classe_id IN (SELECT i.classe_id FROM ent_affectation i
                       WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.date_debut <= $3::date AND (i.date_fin IS NULL OR i.date_fin >= $3::date)))
              ORDER BY p.du",
        )
        .bind(etab)
        .bind(eleve)
        .bind(maintenant.date_naive())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| MonBtsStage { libelle: r.get("libelle"), du: r.get("du"), au: r.get("au") })
        .collect();
        tx.commit().await.map_err(db)?;
        if candidatures.is_empty() && attestations.is_empty() {
            return Ok(None);
        }
        Ok(Some(MonBtsVue { eleve_id: eleve, candidatures, benefices, attestations, stages }))
    }
}

async fn attestations_tx(conn: &mut sqlx::PgConnection, etab: Uuid, eleve: Uuid) -> Result<Vec<AttestationVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT a.id, a.eleve_id, a.referentiel_id, a.total_credits, a.conseil_consulte_le, a.delivree_le, a.remplace_id,
                EXISTS (SELECT 1 FROM ent_bts_attestation b WHERE b.etablissement_id = a.etablissement_id AND b.remplace_id = a.id) AS remplacee
           FROM ent_bts_attestation a WHERE a.etablissement_id = $1 AND a.eleve_id = $2 ORDER BY a.delivree_le DESC, a.id DESC",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| AttestationVue {
            id: r.get("id"),
            eleve_id: r.get("eleve_id"),
            referentiel_id: r.get("referentiel_id"),
            total_credits: r.get("total_credits"),
            conseil_consulte_le: r.get("conseil_consulte_le"),
            delivree_le: r.get("delivree_le"),
            remplace_id: r.get("remplace_id"),
            remplacee: r.get("remplacee"),
        })
        .collect())
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    #[test]
    fn jours_ouvres_compte_du_lundi_au_vendredi() {
        let lundi = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        assert_eq!(jours_ouvres(lundi, lundi + chrono::Duration::days(6)), 5);
        assert_eq!(jours_ouvres(lundi, lundi + chrono::Duration::days(13)), 10);
        assert_eq!(jours_ouvres(lundi + chrono::Duration::days(5), lundi + chrono::Duration::days(6)), 0);
    }

    #[test]
    fn les_alertes_de_stage_suivent_les_seuils_du_domaine() {
        // 9 semaines (45 jours) : gratification (> 44) ; 27 semaines chez un organisme : plafond (> 132 jours).
        assert!(regles::alertes_stage(45, 45, 0).iter().any(|a| libelle_alerte(a) == "gratification"));
        assert!(regles::alertes_stage(135, 135, 0).iter().any(|a| libelle_alerte(a) == "plafond"));
        assert!(regles::alertes_stage(10, 10, 25).iter().any(|a| libelle_alerte(a) == "sous_le_minimum"));
    }
}
