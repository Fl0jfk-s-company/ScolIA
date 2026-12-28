//! Socle 51, lot PBA11 : **financement des contrats d'apprentissage par les OPCO** (modèle M2 : l'établissement est CFA).
//! Conception : `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §15, §20.9 ; R-PBA30 à R-PBA33.
//!
//! * Seuls les contrats de source `scolia` sont financés ici : en M1, le CFA partenaire le fait dans son logiciel.
//! * Aucun montant codé : barèmes (NPEC) saisis et versionnés, participation de l'employeur saisie au cas par cas.
//! * Une facture émise et son suivi sont en ajout seul ; une rupture ou un avenant se corrige par solde ou avoir.
//! * Le certificat de réalisation (heures réalisées d'après l'alternance et l'assiduité) est signé par la direction et accompagne la
//!   facture de solde. Rien n'est envoyé à l'OPCO par ScolIA : la personne transmet les documents.

use crate::cfa_calcul::*;
use crate::internat_nuit::{conflit, db, refus};
use crate::postbac_pba7::lieux_sur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages_pdf::{rendre, Bloc};
use chrono::{Datelike, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NouveauBareme {
    pub diplome_code: String,
    pub branche_code: String,
    pub montant_annuel_centimes: i64,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Bareme {
    pub id: Uuid,
    pub diplome_code: String,
    pub branche_code: String,
    pub montant_annuel_centimes: i64,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Echeance {
    pub id: Uuid,
    pub annee: i16,
    pub rang: i16,
    pub montant_centimes: i64,
    pub exigible_le: NaiveDate,
    pub annulee: bool,
    pub facture_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossierFinancement {
    pub prise_en_charge_id: Uuid,
    pub montant_annuel_centimes: i64,
    pub total_du_centimes: i64,
    /// Le contrat a changé (rupture, avenant) depuis le dernier calcul : rien ne se facture avant de recalculer.
    pub a_recalculer: bool,
    pub echeances: Vec<Echeance>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct EcheanceAFacturer {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub apprenti: String,
    pub annee: i16,
    pub rang: i16,
    pub montant_centimes: i64,
    pub exigible_le: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactureCfa {
    pub id: Uuid,
    pub numero: String,
    pub contrat_id: Uuid,
    pub apprenti: String,
    pub destinataire: String,
    pub montant_centimes: i64,
    pub emise_le: NaiveDate,
    pub encaisse_centimes: i64,
    /// `emise`, `rejetee`, `partielle`, `reglee` ou `avoir`.
    pub statut: String,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Certificat {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub jours_centre: i32,
    pub minutes_prevues: i64,
    pub minutes_realisees: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heures {
    pub jours_centre: i32,
    pub minutes_prevues: i64,
    pub minutes_realisees: i64,
}

#[derive(sqlx::FromRow)]
pub(crate) struct ContratFin {
    pub eleve_id: Uuid,
    pub source: String,
    pub diplome_code: String,
    pub numero_depot: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub etat: String,
    pub rupture_le: Option<NaiveDate>,
}

impl ContratFin {
    fn rompu(&self) -> bool {
        self.etat == "rompu" || self.etat == "rompu_essai"
    }
    /// Dernier jour financé : fin du contrat, ou fin du mois entamé à la rupture.
    fn fin_due(&self) -> NaiveDate {
        match self.rupture_le {
            Some(r) if self.rompu() => fin_due_apres_rupture(self.debut, self.fin, r),
            _ => self.fin,
        }
    }
    /// Dernier jour réellement vécu en contrat.
    pub(crate) fn dernier_jour(&self) -> NaiveDate {
        match self.rupture_le {
            Some(r) if self.rompu() => r.min(self.fin),
            _ => self.fin,
        }
    }
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

pub(crate) fn euros(c: i64) -> String {
    format!(
        "{}{},{:02} €",
        if c < 0 { "-" } else { "" },
        c.unsigned_abs() / 100,
        c.unsigned_abs() % 100
    )
}

fn heures_fr(minutes: i64) -> String {
    format!("{} h {:02}", minutes / 60, minutes % 60)
}

pub(crate) async fn contrat_fin(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    contrat: Uuid,
) -> Result<ContratFin, EntDbError> {
    sqlx::query_as(
        "SELECT c.eleve_id, c.source, c.diplome_code, c.numero_depot, c.debut, c.fin, c.etat, \
                (SELECT f.date_effet FROM ent_apprentissage_contrat_fait f WHERE f.etablissement_id = c.etablissement_id \
                    AND f.contrat_id = c.id AND f.nature = 'rupture' ORDER BY f.a DESC LIMIT 1) AS rupture_le \
           FROM ent_apprentissage_contrat c WHERE c.etablissement_id = $1 AND c.id = $2 FOR UPDATE OF c",
    )
    .bind(etab)
    .bind(contrat)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn reglage_conn(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<Reglage, EntDbError> {
    let l: Option<(i32, i16, i16, i16, i16, i16, i16, i32)> = sqlx::query_as(
        "SELECT minutes_par_jour, pct_1, pct_2, pct_3, pct_4, mois_2, mois_3, delai_recap_heures FROM ent_opco_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.map_or_else(Reglage::default, |r| Reglage {
        minutes_par_jour: r.0,
        pct: [r.1, r.2, r.3, r.4],
        mois: [r.5, r.6],
        delai_recap_heures: r.7,
    }))
}

/// Heures en centre : jours du calendrier d'alternance attendus au centre × durée d'une journée, moins les minutes manquées.
pub(crate) async fn heures_conn(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Heures, EntDbError> {
    if au < du {
        return Ok(Heures {
            jours_centre: 0,
            minutes_prevues: 0,
            minutes_realisees: 0,
        });
    }
    let r = reglage_conn(conn, etab).await?;
    // `lieux_sur` borne une période à 1200 jours ; un contrat peut aller jusqu'à 4 ans.
    let mut centre = Vec::new();
    let mut debut = du;
    while debut <= au {
        let fin = (debut + chrono::Duration::days(1199)).min(au);
        centre.extend(
            lieux_sur(conn, etab, eleve, debut, fin)
                .await?
                .into_iter()
                .filter(|(_, l)| l == "centre")
                .map(|(j, _)| j),
        );
        debut = fin + chrono::Duration::days(1);
    }
    let (manquees,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(minutes_manquees), 0)::bigint FROM ent_asd_demi_journee WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = ANY($3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(&centre)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let prevues = centre.len() as i64 * i64::from(r.minutes_par_jour);
    Ok(Heures {
        jours_centre: centre.len() as i32,
        minutes_prevues: prevues,
        minutes_realisees: (prevues - manquees).max(0),
    })
}

async fn inserer_lignes(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    pec: Uuid,
    lignes: &[Ligne],
) -> Result<(), EntDbError> {
    for l in lignes {
        sqlx::query(
            "INSERT INTO ent_opco_echeance (id, etablissement_id, prise_en_charge_id, annee, rang, montant_centimes, exigible_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(pec)
        .bind(l.annee)
        .bind(l.rang)
        .bind(l.montant)
        .bind(l.exigible_le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

impl PgEnt {
    async fn financement_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageFinancement)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Lecture ouverte à qui finance ou certifie.
    async fn financement_lire_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageCertifier)
            .await?
        {
            return Ok(());
        }
        self.financement_exiger(etab, acteur, role).await
    }

    pub async fn opco_reglage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Reglage, EntDbError> {
        self.financement_lire_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        reglage_conn(&mut tx, etab).await
    }

    pub async fn opco_reglage_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: &Reglage,
    ) -> Result<(), EntDbError> {
        self.financement_exiger(etab, acteur, role).await?;
        if r.pct.iter().any(|p| !(0..=100).contains(p))
            || r.pct.iter().map(|p| i32::from(*p)).sum::<i32>() != 100
        {
            return Err(refus("les quatre pourcentages totalisent 100"));
        }
        if !(60..=720).contains(&r.minutes_par_jour)
            || r.mois.iter().any(|m| !(0..=11).contains(m))
            || r.mois[0] > r.mois[1]
            || !(0..=168).contains(&r.delai_recap_heures)
        {
            return Err(refus("réglage hors bornes (journée de 1 à 12 h, mois de 0 à 11 croissants, délai de 0 à 168 h)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_opco_reglage (etablissement_id, minutes_par_jour, pct_1, pct_2, pct_3, pct_4, mois_2, mois_3, delai_recap_heures) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT (etablissement_id) DO UPDATE SET minutes_par_jour = EXCLUDED.minutes_par_jour, \
                pct_1 = EXCLUDED.pct_1, pct_2 = EXCLUDED.pct_2, pct_3 = EXCLUDED.pct_3, pct_4 = EXCLUDED.pct_4, mois_2 = EXCLUDED.mois_2, \
                mois_3 = EXCLUDED.mois_3, delai_recap_heures = EXCLUDED.delai_recap_heures, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.minutes_par_jour)
        .bind(r.pct[0])
        .bind(r.pct[1])
        .bind(r.pct[2])
        .bind(r.pct[3])
        .bind(r.mois[0])
        .bind(r.mois[1])
        .bind(r.delai_recap_heures)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-240 : enregistre une version de barème. Le barème précédent, s'il est ouvert et antérieur, est clos la veille.
    pub async fn npec_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouveauBareme,
    ) -> Result<Uuid, EntDbError> {
        self.financement_exiger(etab, acteur, role).await?;
        let diplome = n.diplome_code.trim();
        let branche = n.branche_code.trim();
        if diplome.is_empty() || diplome.chars().count() > 40 || branche.chars().count() > 40 {
            return Err(refus("diplôme requis (40 caractères au plus)"));
        }
        if !(1..=100_000_000).contains(&n.montant_annuel_centimes) {
            return Err(refus("montant annuel hors bornes"));
        }
        if n.au.is_some_and(|a| a < n.du) {
            return Err(refus("la fin du barème précède son début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_npec_bareme SET au = $4::date - 1 WHERE etablissement_id = $1 AND diplome_code = $2 AND branche_code = $3 \
               AND au IS NULL AND du < $4",
        )
        .bind(etab)
        .bind(diplome)
        .bind(branche)
        .bind(n.du)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_npec_bareme (id, etablissement_id, diplome_code, branche_code, montant_annuel_centimes, du, au, reference, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(diplome)
        .bind(branche)
        .bind(n.montant_annuel_centimes)
        .bind(n.du)
        .bind(n.au)
        .bind(n.reference.as_deref())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01") => conflit("un barème couvre déjà une partie de cette période"),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn npec_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Bareme>, EntDbError> {
        self.financement_lire_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, diplome_code, branche_code, montant_annuel_centimes, du, au, reference FROM ent_npec_bareme \
              WHERE etablissement_id = $1 ORDER BY diplome_code, branche_code, du DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// PBA-241, 242 : prise en charge d'un contrat ScolIA au barème en vigueur à son début, et son échéancier.
    pub async fn opco_prendre_en_charge(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        branche: &str,
    ) -> Result<Uuid, EntDbError> {
        self.financement_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = contrat_fin(&mut tx, etab, contrat).await?;
        if c.source != "scolia" {
            return Err(conflit(
                "ce contrat est géré par un CFA partenaire : son financement se fait chez lui",
            ));
        }
        if c.etat == "projet" || c.etat == "refuse_depot" {
            return Err(conflit(
                "le contrat doit être signé avant la prise en charge",
            ));
        }
        let bareme: Option<(Uuid, i64)> = sqlx::query_as(
            "SELECT id, montant_annuel_centimes FROM ent_npec_bareme WHERE etablissement_id = $1 AND diplome_code = $2 AND branche_code = $3 \
               AND du <= $4 AND (au IS NULL OR au >= $4)",
        )
        .bind(etab)
        .bind(&c.diplome_code)
        .bind(branche.trim())
        .bind(c.debut)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (bareme_id, annuel) = bareme.ok_or_else(|| {
            conflit("aucun barème pour ce diplôme et cette branche à la date de début du contrat")
        })?;
        let r = reglage_conn(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_opco_prise_en_charge (id, etablissement_id, contrat_id, bareme_id, montant_annuel_centimes, fin_calculee, rompu_calcule, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(bareme_id)
        .bind(annuel)
        .bind(c.fin_due())
        .bind(c.rompu())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce contrat est déjà pris en charge"),
            _ => db(e),
        })?;
        inserer_lignes(
            &mut tx,
            etab,
            id,
            &lignes_restantes(annuel, c.debut, c.fin_due(), c.rompu(), &[], &r),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-245 : recalcule après une rupture ou un avenant. Les factures émises restent ; la différence devient solde ou avoir.
    pub async fn opco_recalculer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<(), EntDbError> {
        self.financement_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = contrat_fin(&mut tx, etab, contrat).await?;
        let pec: Option<(Uuid, i64)> = sqlx::query_as(
            "SELECT id, montant_annuel_centimes FROM ent_opco_prise_en_charge WHERE etablissement_id = $1 AND contrat_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (pec, annuel) = pec.ok_or_else(introuvable)?;
        let factures: Vec<(i16, i16, i64)> = sqlx::query_as(
            "SELECT e.annee, e.rang, f.montant_centimes FROM ent_opco_echeance e JOIN ent_opco_facture f \
                 ON f.etablissement_id = e.etablissement_id AND f.echeance_id = e.id \
              WHERE e.etablissement_id = $1 AND e.prise_en_charge_id = $2 AND e.rang <> 5",
        )
        .bind(etab)
        .bind(pec)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_opco_echeance e SET annulee_le = now() WHERE e.etablissement_id = $1 AND e.prise_en_charge_id = $2 AND e.rang <> 5 \
               AND e.annulee_le IS NULL AND NOT EXISTS (SELECT 1 FROM ent_opco_facture f WHERE f.etablissement_id = $1 AND f.echeance_id = e.id)",
        )
        .bind(etab)
        .bind(pec)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = reglage_conn(&mut tx, etab).await?;
        inserer_lignes(
            &mut tx,
            etab,
            pec,
            &lignes_restantes(annuel, c.debut, c.fin_due(), c.rompu(), &factures, &r),
        )
        .await?;
        sqlx::query("UPDATE ent_opco_prise_en_charge SET fin_calculee = $3, rompu_calcule = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(pec)
            .bind(c.fin_due())
            .bind(c.rompu())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn opco_dossier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<DossierFinancement, EntDbError> {
        self.financement_lire_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = contrat_fin(&mut tx, etab, contrat).await?;
        let pec: Option<(Uuid, i64, NaiveDate, bool)> = sqlx::query_as(
            "SELECT id, montant_annuel_centimes, fin_calculee, rompu_calcule FROM ent_opco_prise_en_charge WHERE etablissement_id = $1 AND contrat_id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (pec, annuel, fin_calculee, rompu_calcule) = pec.ok_or_else(introuvable)?;
        let echeances = sqlx::query_as(
            "SELECT e.id, e.annee, e.rang, e.montant_centimes, e.exigible_le, (e.annulee_le IS NOT NULL) AS annulee, f.id AS facture_id \
               FROM ent_opco_echeance e LEFT JOIN ent_opco_facture f ON f.etablissement_id = e.etablissement_id AND f.echeance_id = e.id \
              WHERE e.etablissement_id = $1 AND e.prise_en_charge_id = $2 ORDER BY e.annee, e.exigible_le, e.rang",
        )
        .bind(etab)
        .bind(pec)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(DossierFinancement {
            prise_en_charge_id: pec,
            montant_annuel_centimes: annuel,
            total_du_centimes: montant_du(annuel, c.debut, c.fin_due()),
            a_recalculer: c.rompu() != rompu_calcule || c.fin_due() != fin_calculee,
            echeances,
        })
    }

    /// Échéances arrivées à date et pas encore facturées (à facturer), les plus anciennes d'abord.
    pub async fn opco_a_facturer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EcheanceAFacturer>, EntDbError> {
        self.financement_lire_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT e.id, p.contrat_id, (el.prenom || ' ' || el.nom) AS apprenti, e.annee, e.rang, e.montant_centimes, e.exigible_le \
               FROM ent_opco_echeance e \
               JOIN ent_opco_prise_en_charge p ON p.etablissement_id = e.etablissement_id AND p.id = e.prise_en_charge_id \
               JOIN ent_apprentissage_contrat c ON c.etablissement_id = p.etablissement_id AND c.id = p.contrat_id \
               JOIN ent_eleve el ON el.etablissement_id = c.etablissement_id AND el.id = c.eleve_id \
              WHERE e.etablissement_id = $1 AND e.annulee_le IS NULL AND e.exigible_le <= ent_aujourdhui_etab($1, now()) \
                AND NOT EXISTS (SELECT 1 FROM ent_opco_facture f WHERE f.etablissement_id = $1 AND f.echeance_id = e.id) \
              ORDER BY e.exigible_le, apprenti, e.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// PBA-243 : émet la facture d'une échéance arrivée à date. Le solde de fin de contrat exige un certificat de réalisation.
    pub async fn opco_facturer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        echeance: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.financement_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<(Uuid, i16, i16, i64, NaiveDate, bool)> = sqlx::query_as(
            "SELECT p.contrat_id, e.annee, e.rang, e.montant_centimes, e.exigible_le, (e.annulee_le IS NOT NULL) \
               FROM ent_opco_echeance e JOIN ent_opco_prise_en_charge p ON p.etablissement_id = e.etablissement_id AND p.id = e.prise_en_charge_id \
              WHERE e.etablissement_id = $1 AND e.id = $2",
        )
        .bind(etab)
        .bind(echeance)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (contrat, annee, rang, montant, exigible, annulee) = e.ok_or_else(introuvable)?;
        // Verrou du contrat : un recalcul concurrent ne peut pas annuler l'échéance pendant son émission.
        let c = contrat_fin(&mut tx, etab, contrat).await?;
        let (annulee_maintenant, deja, aujourdhui, fin_calculee, rompu_calcule): (bool, bool, NaiveDate, NaiveDate, bool) = sqlx::query_as(
            "SELECT e.annulee_le IS NOT NULL, EXISTS (SELECT 1 FROM ent_opco_facture f WHERE f.etablissement_id = $1 AND f.echeance_id = e.id), \
                    ent_aujourdhui_etab($1, now()), p.fin_calculee, p.rompu_calcule \
               FROM ent_opco_echeance e JOIN ent_opco_prise_en_charge p ON p.etablissement_id = e.etablissement_id AND p.id = e.prise_en_charge_id \
              WHERE e.etablissement_id = $1 AND e.id = $2",
        )
        .bind(etab)
        .bind(echeance)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if annulee || annulee_maintenant {
            return Err(conflit(
                "cette échéance a été remplacée par un nouveau calcul",
            ));
        }
        if deja {
            return Err(conflit("cette échéance est déjà facturée"));
        }
        if rang != RANG_PARTICIPATION && (c.rompu() != rompu_calcule || c.fin_due() != fin_calculee)
        {
            return Err(conflit(
                "le contrat a changé : recalculez la prise en charge avant de facturer",
            ));
        }
        if exigible > aujourdhui {
            return Err(conflit("cette échéance n'est pas encore arrivée à date"));
        }
        let derniere_annee = tranches(1, c.debut, c.fin_due()).last().map_or(1, |t| t.0);
        let certificat: Option<Uuid> = if rang == RANG_SOLDE && annee >= derniere_annee {
            let l: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_apprentissage_certificat WHERE etablissement_id = $1 AND contrat_id = $2 AND au >= $3 ORDER BY signe_le DESC LIMIT 1",
            )
            .bind(etab)
            .bind(contrat)
            .bind(c.dernier_jour())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            Some(l.ok_or_else(|| conflit("le solde attend un certificat de réalisation signé jusqu'à la fin du contrat"))?.0)
        } else {
            None
        };
        // Numérotation continue par année civile : un verrou d'établissement sérialise les émissions.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_opco_facture:' || $1::text, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let an = aujourdhui.year() as i16;
        let (numero,): (i32,) =
            sqlx::query_as("SELECT COALESCE(MAX(numero), 0) + 1 FROM ent_opco_facture WHERE etablissement_id = $1 AND annee_civile = $2")
                .bind(etab)
                .bind(an)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_opco_facture (id, etablissement_id, echeance_id, annee_civile, numero, destinataire, montant_centimes, emise_le, certificat_id, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(echeance)
        .bind(an)
        .bind(numero)
        .bind(if rang == RANG_PARTICIPATION { "employeur" } else { "opco" })
        .bind(montant)
        .bind(aujourdhui)
        .bind(certificat)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Facture d'un geste tout ce qui est arrivé à date. Rend le nombre émis et, pour chaque échéance retenue, la raison.
    pub async fn opco_facturer_tout(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(usize, Vec<(Uuid, String)>), EntDbError> {
        self.financement_exiger(etab, acteur, role).await?;
        let mut emises = 0;
        let mut retenues = Vec::new();
        for e in self.opco_a_facturer(etab, acteur, role).await? {
            match self.opco_facturer(etab, acteur, role, e.id).await {
                Ok(_) => emises += 1,
                Err(EntDbError::Refus(_, m)) => retenues.push((e.id, m.to_string())),
                Err(err) => return Err(err),
            }
        }
        Ok((emises, retenues))
    }

    /// PBA-248 : participation de l'employeur, montant saisi (aucun barème codé), facturable tout de suite.
    pub async fn opco_participation(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        montant_centimes: i64,
    ) -> Result<Uuid, EntDbError> {
        self.financement_exiger(etab, acteur, role).await?;
        if !(1..=100_000_000).contains(&montant_centimes) {
            return Err(refus("montant hors bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_opco_prise_en_charge WHERE etablissement_id = $1 AND contrat_id = $2 FOR UPDATE")
            .bind(etab)
            .bind(contrat)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (pec,) = p.ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_opco_echeance (id, etablissement_id, prise_en_charge_id, annee, rang, montant_centimes, exigible_le) \
             VALUES ($1,$2,$3,1,5,$4,ent_aujourdhui_etab($2, now()))",
        )
        .bind(id)
        .bind(etab)
        .bind(pec)
        .bind(montant_centimes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-246, 247 : encaissement, rejet de l'OPCO (motif obligatoire) ou rejet traité.
    #[allow(clippy::too_many_arguments)]
    pub async fn opco_suivi(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        facture: Uuid,
        nature: &str,
        le: NaiveDate,
        montant_centimes: Option<i64>,
        motif: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.financement_exiger(etab, acteur, role).await?;
        let motif = motif.map(str::trim).filter(|m| !m.is_empty());
        match nature {
            "encaissement" if montant_centimes.is_some_and(|m| m > 0) => {}
            "rejet" if montant_centimes.is_none() && motif.is_some() => {}
            "rejet_traite" if montant_centimes.is_none() => {}
            _ => {
                return Err(refus(
                    "suivi incomplet : un encaissement porte un montant, un rejet son motif",
                ))
            }
        }
        if motif.is_some_and(|m| m.chars().count() > 500) {
            return Err(refus("motif de 500 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_opco_suivi:' || $1::text, 0))",
        )
        .bind(facture)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let f: Option<(i64, i64, bool)> = sqlx::query_as(
            "SELECT f.montant_centimes, \
                    COALESCE((SELECT SUM(s.montant_centimes) FROM ent_opco_facture_suivi s WHERE s.etablissement_id = $1 AND s.facture_id = f.id), 0)::bigint, \
                    COALESCE((SELECT s.nature = 'rejet' FROM ent_opco_facture_suivi s WHERE s.etablissement_id = $1 AND s.facture_id = f.id \
                        AND s.nature <> 'encaissement' ORDER BY s.cree_le DESC, s.id DESC LIMIT 1), false) \
               FROM ent_opco_facture f WHERE f.etablissement_id = $1 AND f.id = $2",
        )
        .bind(etab)
        .bind(facture)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (du, encaisse, rejetee) = f.ok_or_else(introuvable)?;
        if du < 0 {
            return Err(conflit("un avoir ne s'encaisse ni ne se rejette"));
        }
        if nature == "encaissement" && encaisse + montant_centimes.unwrap_or(0) > du {
            return Err(conflit("l'encaissement dépasse le montant de la facture"));
        }
        if nature == "rejet_traite" && !rejetee {
            return Err(conflit("aucun rejet en attente sur cette facture"));
        }
        sqlx::query(
            "INSERT INTO ent_opco_facture_suivi (id, etablissement_id, facture_id, nature, le, montant_centimes, motif, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(facture)
        .bind(nature)
        .bind(le)
        .bind(montant_centimes)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn opco_factures(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<FactureCfa>, EntDbError> {
        self.financement_lire_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, i16, i32, Uuid, String, String, i64, NaiveDate, i64, bool)> = sqlx::query_as(
            "SELECT f.id, f.annee_civile, f.numero, p.contrat_id, (el.prenom || ' ' || el.nom), f.destinataire, f.montant_centimes, f.emise_le, \
                    COALESCE((SELECT SUM(s.montant_centimes) FROM ent_opco_facture_suivi s WHERE s.etablissement_id = $1 AND s.facture_id = f.id), 0)::bigint, \
                    COALESCE((SELECT s.nature = 'rejet' FROM ent_opco_facture_suivi s WHERE s.etablissement_id = $1 AND s.facture_id = f.id \
                        AND s.nature <> 'encaissement' ORDER BY s.cree_le DESC, s.id DESC LIMIT 1), false) \
               FROM ent_opco_facture f \
               JOIN ent_opco_echeance e ON e.etablissement_id = f.etablissement_id AND e.id = f.echeance_id \
               JOIN ent_opco_prise_en_charge p ON p.etablissement_id = e.etablissement_id AND p.id = e.prise_en_charge_id \
               JOIN ent_apprentissage_contrat c ON c.etablissement_id = p.etablissement_id AND c.id = p.contrat_id \
               JOIN ent_eleve el ON el.etablissement_id = c.etablissement_id AND el.id = c.eleve_id \
              WHERE f.etablissement_id = $1 ORDER BY f.annee_civile DESC, f.numero DESC LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    an,
                    numero,
                    contrat_id,
                    apprenti,
                    destinataire,
                    montant,
                    emise_le,
                    encaisse,
                    rejetee,
                )| {
                    let statut = if montant < 0 {
                        "avoir"
                    } else if encaisse >= montant {
                        "reglee"
                    } else if rejetee {
                        "rejetee"
                    } else if encaisse > 0 {
                        "partielle"
                    } else {
                        "emise"
                    };
                    FactureCfa {
                        id,
                        numero: format!("CFA-{an}-{numero:06}"),
                        contrat_id,
                        apprenti,
                        destinataire,
                        montant_centimes: montant,
                        emise_le,
                        encaisse_centimes: encaisse,
                        statut: statut.to_string(),
                    }
                },
            )
            .collect())
    }

    pub async fn opco_facture_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        facture: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let f = self
            .opco_factures(etab, acteur, role)
            .await?
            .into_iter()
            .find(|f| f.id == facture)
            .ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = contrat_fin(&mut tx, etab, f.contrat_id).await?;
        let (centre, employeur): (String, String) = sqlx::query_as(
            "SELECT COALESCE((SELECT nom FROM ent_etablissement WHERE id = $1), 'Organisme de formation'), e.raison_sociale FROM ent_apprentissage_contrat c \
               JOIN ent_entreprise e ON e.etablissement_id = c.etablissement_id AND e.id = c.employeur_entreprise_id \
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(f.contrat_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let titre = if f.montant_centimes < 0 {
            "Avoir"
        } else {
            "Facture"
        };
        let blocs = vec![
            Bloc::Titre(format!("{titre} {}", f.numero)),
            Bloc::Paragraphe(format!("Organisme de formation : {centre}")),
            Bloc::Paragraphe(format!(
                "Destinataire : {}",
                if f.destinataire == "employeur" {
                    employeur.clone()
                } else {
                    "Opérateur de compétences (OPCO)".to_string()
                }
            )),
            Bloc::Paragraphe(format!("Émis le {}", f.emise_le.format("%d/%m/%Y"))),
            Bloc::Espace,
            Bloc::Paragraphe(format!(
                "Apprenti : {} — Employeur : {employeur}",
                f.apprenti
            )),
            Bloc::Paragraphe(format!(
                "Contrat {} du {} au {} — diplôme {}",
                c.numero_depot
                    .as_deref()
                    .unwrap_or("(sans numéro de dépôt)"),
                c.debut.format("%d/%m/%Y"),
                c.dernier_jour().format("%d/%m/%Y"),
                c.diplome_code
            )),
            Bloc::Espace,
            Bloc::Ligne {
                gauche: if f.destinataire == "employeur" {
                    "Participation de l'employeur".into()
                } else {
                    "Prise en charge de la formation".into()
                },
                droite: euros(f.montant_centimes),
                gras: true,
            },
        ];
        Ok(rendre(&f.numero, &blocs))
    }

    /// Heures prévues et réalisées en centre d'un contrat, sur la période demandée bornée à la vie du contrat.
    pub async fn apprentissage_heures(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Heures, EntDbError> {
        self.financement_lire_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = contrat_fin(&mut tx, etab, contrat).await?;
        heures_conn(
            &mut tx,
            etab,
            c.eleve_id,
            du.max(c.debut),
            au.min(c.dernier_jour()),
        )
        .await
    }

    /// PBA-244 : la direction signe le certificat de réalisation d'une période écoulée ; les heures sont figées.
    pub async fn certificat_signer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageCertifier)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = contrat_fin(&mut tx, etab, contrat).await?;
        if c.source != "scolia" {
            return Err(conflit(
                "en partenariat avec un CFA, ScolIA ne signe pas de certificat de réalisation",
            ));
        }
        let (aujourdhui,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if du < c.debut || au > c.dernier_jour() || au < du {
            return Err(refus("la période sort de la vie du contrat"));
        }
        if au > aujourdhui {
            return Err(refus("on ne certifie que des heures passées"));
        }
        let h = heures_conn(&mut tx, etab, c.eleve_id, du, au).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_certificat (id, etablissement_id, contrat_id, du, au, jours_centre, minutes_prevues, minutes_realisees, signe_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(du)
        .bind(au)
        .bind(h.jours_centre)
        .bind(h.minutes_prevues)
        .bind(h.minutes_realisees)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn certificats(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<Certificat>, EntDbError> {
        self.financement_lire_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, contrat_id, du, au, jours_centre, minutes_prevues, minutes_realisees FROM ent_apprentissage_certificat \
              WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY au DESC, signe_le DESC",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    pub async fn certificat_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        certificat: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.financement_lire_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, NaiveDate, NaiveDate, i32, i64, i64, NaiveDate)> = sqlx::query_as(
            "SELECT contrat_id, du, au, jours_centre, minutes_prevues, minutes_realisees, signe_le::date FROM ent_apprentissage_certificat \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(certificat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (contrat, du, au, jours, prevues, realisees, signe_le) = l.ok_or_else(introuvable)?;
        let (centre, apprenti, employeur, diplome): (String, String, String, String) = sqlx::query_as(
            "SELECT COALESCE((SELECT nom FROM ent_etablissement WHERE id = $1), 'Organisme de formation'), el.prenom || ' ' || el.nom, e.raison_sociale, c.diplome_code \
               FROM ent_apprentissage_contrat c \
               JOIN ent_eleve el ON el.etablissement_id = c.etablissement_id AND el.id = c.eleve_id \
               JOIN ent_entreprise e ON e.etablissement_id = c.etablissement_id AND e.id = c.employeur_entreprise_id \
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let blocs = vec![
            Bloc::Titre("Certificat de réalisation".into()),
            Bloc::Paragraphe(format!("Organisme de formation : {centre}")),
            Bloc::Paragraphe(format!("Apprenti : {apprenti} — Employeur : {employeur}")),
            Bloc::Paragraphe(format!(
                "Action de formation par apprentissage, diplôme {diplome}"
            )),
            Bloc::Paragraphe(format!(
                "Période du {} au {}",
                du.format("%d/%m/%Y"),
                au.format("%d/%m/%Y")
            )),
            Bloc::Espace,
            Bloc::Ligne {
                gauche: "Jours attendus en centre".into(),
                droite: jours.to_string(),
                gras: false,
            },
            Bloc::Ligne {
                gauche: "Heures prévues en centre".into(),
                droite: heures_fr(prevues),
                gras: false,
            },
            Bloc::Ligne {
                gauche: "Heures réalisées".into(),
                droite: heures_fr(realisees),
                gras: true,
            },
            Bloc::Espace,
            Bloc::Paragraphe(format!(
                "Signé le {} par la direction de l'organisme de formation.",
                signe_le.format("%d/%m/%Y")
            )),
            Bloc::Espace,
            Bloc::Paragraphe("Signature et cachet :".into()),
        ];
        Ok(rendre("Certificat de réalisation", &blocs))
    }
}
