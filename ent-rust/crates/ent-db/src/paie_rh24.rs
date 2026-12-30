//! Socle 49 (paie), lot RH24 (`docs/socles/49_PAIE.md` §36.5, §36.10 ; RHP-343 à 349, 365, 366) : états mensuels remis aux
//! payeurs externes (rectorat, DSDEN, EPLE mutualisateur, DGFiP, collectivité). ScolIA ne calcule aucune paie publique : il
//! remet le **service fait et les absences** du mois, contrôlés, arrêtés et signés par la direction.
//!
//! * payeurs déclarés avec format (`fichier`, `pdf_signe`, `demarche_en_ligne`) et **jour limite** ;
//! * l'état est **préparé depuis les faits** du socle 15 (absences validées des engagements dont le régime confirmé est
//!   `suivi_etat` chez ce payeur) et complété par des lignes saisies (service fait, heures) ; **la nature d'une absence est
//!   réduite à une catégorie non médicale** : une absence pour raison de santé ressort `absence`, jamais sa cause (R-RH6) ;
//! * contrôles (RHP-345) puis **arrêt et signature ★** (`rh.etat.arreter`) : l'empreinte SHA-256 du contenu est posée, l'état et
//!   ses lignes deviennent immuables (déclencheurs) ; remise puis accusé ; correction = **état rectificatif** lié (rang + 1) ;
//! * retard (R-RH86) : un état non remis après le jour limite du mois suivant est signalé, avec les agents concernés ;
//! * l'agent voit son état **avant arrêté** et peut le contester (RHP-365) ; la gestion répond.
//!
//! Hors de ce lot : génération du PDF signé et dépôt en objet (socle 7), import des contrats depuis l'export du mutualisateur
//! (RHP-369), plages discontinues d'absence (l'absence est prise sur son intervalle), notification poussée (l'appelant notifie les
//! utilisateurs rendus par `rh_agents_etat_en_retard_a`).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

pub const NATURES_PAYEUR: [&str; 5] = [
    "etat_rectorat",
    "etat_dsden",
    "eple_mutualisateur",
    "dgfip_paye_a_facon",
    "collectivite",
];
pub const FORMATS_PAYEUR: [&str; 3] = ["fichier", "pdf_signe", "demarche_en_ligne"];
/// Catégories non médicales d'une ligne d'état (liste fermée, identique au `CHECK` de la table).
pub const NATURES_LIGNE: [&str; 8] = [
    "service_fait",
    "absence",
    "conge_paye",
    "greve",
    "autorisation_absence",
    "formation",
    "hse",
    "suppleance",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Premier jour du mois suivant.
pub fn mois_suivant(m: NaiveDate) -> NaiveDate {
    let (a, mo) = if m.month() == 12 {
        (m.year() + 1, 1)
    } else {
        (m.year(), m.month() + 1)
    };
    NaiveDate::from_ymd_opt(a, mo, 1).expect("mois valide")
}

/// Date limite de remise de l'état du mois `mois` : le `jour_limite` du mois suivant.
pub fn date_limite(mois: NaiveDate, jour_limite: i16) -> NaiveDate {
    let s = mois_suivant(mois);
    NaiveDate::from_ymd_opt(s.year(), s.month(), jour_limite as u32).expect("jour 1 à 28")
}

/// Empreinte du contenu arrêté : SHA-256 (hex) des lignes triées, du payeur, du mois et du rang.
pub fn empreinte_contenu(
    payeur: Uuid,
    mois: NaiveDate,
    rang: i32,
    lignes: &[EtatPayeurLigneDto],
) -> String {
    let mut l: Vec<String> = lignes
        .iter()
        .map(|x| {
            format!(
                "{}|{}|{}|{}|{}|{}",
                x.engagement_id,
                x.nature_code,
                x.du,
                x.au,
                x.heures_centiemes
                    .map_or(String::from("-"), |h| h.to_string()),
                x.quantite.map_or(String::from("-"), |q| q.to_string()),
            )
        })
        .collect();
    l.sort();
    let mut h = Sha256::new();
    h.update(format!("{payeur}|{mois}|{rang}\n"));
    for x in l {
        h.update(x);
        h.update("\n");
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn verifier_mois(m: NaiveDate) -> Result<(), EntDbError> {
    if m.day() != 1 {
        return Err(refus("le mois est donné par son premier jour"));
    }
    Ok(())
}

fn ecriture_gelee(e: sqlx::Error) -> EntDbError {
    if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23514")) {
        return conflit("cet état est arrêté : on le rectifie par un état rectificatif");
    }
    db(e)
}

#[derive(sqlx::FromRow)]
struct LigneEtat {
    id: Uuid,
    payeur_id: Uuid,
    mois: NaiveDate,
    rang: i32,
    rectifie_id: Option<Uuid>,
    etat: String,
    empreinte: Option<String>,
    remis_le: Option<DateTime<Utc>>,
    accuse_le: Option<DateTime<Utc>>,
    jour_limite: i16,
}

const SELECT_ETAT: &str = "SELECT s.id, s.payeur_id, s.mois, s.rang, s.rectifie_id, s.etat, s.empreinte, s.remis_le, s.accuse_le, \
    p.jour_limite FROM ent_rh_etat_payeur s \
    JOIN ent_rh_payeur_externe p ON p.etablissement_id = s.etablissement_id AND p.id = s.payeur_id";

async fn lignes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    etat: Uuid,
) -> Result<Vec<EtatPayeurLigneDto>, EntDbError> {
    let l: Vec<(Uuid, Uuid, String, NaiveDate, NaiveDate, Option<i64>, Option<i64>, String)> = sqlx::query_as(
        "SELECT id, engagement_id, nature_code, du, au, heures_centiemes, quantite, origine FROM ent_rh_etat_payeur_ligne \
          WHERE etablissement_id = $1 AND etat_id = $2 ORDER BY engagement_id, du, nature_code, id",
    )
    .bind(etab)
    .bind(etat)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, engagement_id, nature_code, du, au, heures_centiemes, quantite, origine)| {
                EtatPayeurLigneDto {
                    id,
                    engagement_id,
                    nature_code,
                    du,
                    au,
                    heures_centiemes,
                    quantite,
                    origine,
                }
            },
        )
        .collect())
}

async fn dto_etat(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneEtat,
    maintenant: DateTime<Utc>,
) -> Result<EtatPayeurDto, EntDbError> {
    let lignes = lignes_de(conn, etab, l.id).await?;
    let en_retard = matches!(l.etat.as_str(), "prepare" | "controle" | "arrete")
        && domain_eleve::horloge::date_paris(maintenant) > date_limite(l.mois, l.jour_limite);
    Ok(EtatPayeurDto {
        id: l.id,
        payeur_id: l.payeur_id,
        mois: l.mois,
        rang: l.rang,
        rectifie_id: l.rectifie_id,
        etat: l.etat,
        empreinte: l.empreinte,
        remis_le: l.remis_le,
        accuse_le: l.accuse_le,
        en_retard,
        lignes,
    })
}

async fn charger_etat(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<LigneEtat, EntDbError> {
    let q = format!(
        "{SELECT_ETAT} WHERE s.etablissement_id = $1 AND s.id = $2{}",
        if verrou { " FOR UPDATE OF s" } else { "" }
    );
    sqlx::query_as(&q)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

impl PgEnt {
    async fn rh_etat_lire(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhEtatArreter)
                .await?;
        }
        Ok(())
    }

    /// Déclare un payeur externe (`rh.payeur.parametrer`).
    pub async fn rh_declarer_payeur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &DeclarerPayeurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PayeurExterneDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhPayeurParametrer)
            .await?;
        let libelle = s.libelle.trim();
        if libelle.is_empty()
            || libelle.chars().count() > 120
            || libelle.chars().any(char::is_control)
        {
            return Err(refus("libellé obligatoire (120 caractères au plus)"));
        }
        if !NATURES_PAYEUR.contains(&s.nature.as_str()) {
            return Err(refus("nature de payeur inconnue"));
        }
        if !FORMATS_PAYEUR.contains(&s.format.as_str()) {
            return Err(refus("format de remise inconnu"));
        }
        if !(1..=28).contains(&s.jour_limite) {
            return Err(refus("jour limite de 1 à 28"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_payeur_externe (id, etablissement_id, libelle, nature, organisme_id, format, jour_limite, \
                    cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(libelle)
        .bind(&s.nature)
        .bind(s.organisme_id)
        .bind(&s.format)
        .bind(s.jour_limite)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => conflit("ce payeur est déjà déclaré"),
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "payeur_declare",
            None,
            Some(id),
            Some(&s.nature),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PayeurExterneDto {
            id,
            libelle: libelle.to_string(),
            nature: s.nature.clone(),
            format: s.format.clone(),
            jour_limite: s.jour_limite,
            actif: true,
        })
    }

    /// Payeurs de l'établissement (`rh.payeur.parametrer`, `rh.etats.exporter` ou `rh.etat.arreter`).
    pub async fn rh_payeurs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PayeurExterneDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhPayeurParametrer)
            .await
            .is_err()
        {
            self.rh_etat_lire(etab, actor, role).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String, i16, bool)> = sqlx::query_as(
            "SELECT id, libelle, nature, format, jour_limite, actif FROM ent_rh_payeur_externe WHERE etablissement_id = $1 ORDER BY libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, libelle, nature, format, jour_limite, actif)| PayeurExterneDto {
                    id,
                    libelle,
                    nature,
                    format,
                    jour_limite,
                    actif,
                },
            )
            .collect())
    }

    /// Prépare l'état d'un mois depuis les faits du socle 15 (`rh.etats.exporter`). Un seul état d'origine par payeur et par mois.
    pub async fn rh_preparer_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        payeur: Uuid,
        s: &PreparerEtatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatPayeurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        verifier_mois(s.mois)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nature: Option<(String, bool)> = sqlx::query_as(
            "SELECT nature, actif FROM ent_rh_payeur_externe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(payeur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (nature, actif) = nature.ok_or_else(introuvable)?;
        if !actif {
            return Err(refus("ce payeur n'est plus actif"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_etat_payeur (id, etablissement_id, payeur_id, mois, rang, etat, prepare_par_user_id, prepare_le) \
             VALUES ($1, $2, $3, $4, 0, 'prepare', $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(payeur)
        .bind(s.mois)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("l'état de ce mois existe déjà pour ce payeur (rectifier plutôt)")
            }
            e => db(e),
        })?;
        // Absences validées des engagements suivis par ce payeur, ramenées à une catégorie non médicale.
        sqlx::query(
            "WITH f AS (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris') AS z) \
             INSERT INTO ent_rh_etat_payeur_ligne (id, etablissement_id, etat_id, engagement_id, nature_code, du, au, origine, source_id, cree_le) \
             SELECT gen_random_uuid(), a.etablissement_id, $3, a.engagement_id, \
                    CASE n.famille WHEN 'conges' THEN 'conge_paye' WHEN 'greve' THEN 'greve' \
                         WHEN 'autorisation' THEN 'autorisation_absence' WHEN 'representation' THEN 'autorisation_absence' \
                         ELSE 'absence' END, \
                    GREATEST((a.debut AT TIME ZONE f.z)::date, $4::date), \
                    LEAST(((a.fin - interval '1 microsecond') AT TIME ZONE f.z)::date, ($4::date + interval '1 month' - interval '1 day')::date), \
                    'absence_socle15', a.id, $5 \
               FROM ent_absp_absence a \
               CROSS JOIN f \
               LEFT JOIN ent_absp_nature n ON n.id = a.nature_id \
              WHERE a.etablissement_id = $1 AND a.cause = 'rh' \
                AND a.etat IN ('validee', 'prise_en_compte', 'decision_employeur', 'traitee', 'close', 'passee') \
                AND (a.debut AT TIME ZONE f.z) < ($4::date + interval '1 month') AND (a.fin AT TIME ZONE f.z) > $4::date \
                AND EXISTS (SELECT 1 FROM ent_rh_regime_engagement r WHERE r.etablissement_id = a.etablissement_id AND r.engagement_id = a.engagement_id \
                    AND r.etat = 'confirme' AND r.traitement = 'suivi_etat' AND r.payeur_type = $6 \
                    AND daterange(r.du, r.au, '[]') && daterange($4::date, ($4::date + interval '1 month')::date, '[)'))",
        )
        .bind(etab)
        .bind(actor)
        .bind(id)
        .bind(s.mois)
        .bind(maintenant)
        .bind(&nature)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "etat_prepare",
            None,
            Some(id),
            Some(&nature),
            maintenant,
        )
        .await?;
        let l = charger_etat(&mut tx, etab, id, false).await?;
        let dto = dto_etat(&mut tx, etab, l, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Ajoute une ligne saisie (service fait, heures, suppléance…) à un état non arrêté (`rh.etats.exporter`).
    pub async fn rh_saisir_ligne_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        s: &SaisirLigneEtatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatPayeurLigneDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        if !NATURES_LIGNE.contains(&s.nature_code.as_str()) {
            return Err(refus(
                "nature de ligne inconnue (catégories non médicales seulement)",
            ));
        }
        if s.au < s.du {
            return Err(refus("la fin précède le début"));
        }
        if s.heures_centiemes
            .is_some_and(|h| !(0..=74_400).contains(&h))
            || s.quantite.is_some_and(|q| !(0..=1_000_000).contains(&q))
        {
            return Err(refus("heures ou quantité hors limites"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_etat(&mut tx, etab, etat, true).await?;
        if matches!(e.etat.as_str(), "arrete" | "remis" | "accuse") {
            return Err(conflit(
                "cet état est arrêté : on le rectifie par un état rectificatif",
            ));
        }
        let fin_mois = mois_suivant(e.mois).pred_opt().expect("jour précédent");
        if s.du < e.mois || s.au > fin_mois {
            return Err(refus("la ligne doit rester dans le mois de l'état"));
        }
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_rh_regime_engagement r \
               JOIN ent_rh_payeur_externe p ON p.etablissement_id = r.etablissement_id AND p.id = $3 \
              WHERE r.etablissement_id = $1 AND r.engagement_id = $2 AND r.etat = 'confirme' AND r.traitement = 'suivi_etat' \
                AND r.payeur_type = p.nature AND daterange(r.du, r.au, '[]') && daterange($4::date, $5::date, '[]') LIMIT 1",
        )
        .bind(etab)
        .bind(s.engagement_id)
        .bind(e.payeur_id)
        .bind(s.du)
        .bind(s.au)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(refus(
                "cet engagement n'a pas de régime confirmé « suivi + état » chez ce payeur",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_etat_payeur_ligne (id, etablissement_id, etat_id, engagement_id, nature_code, du, au, \
                    heures_centiemes, quantite, origine, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'saisie', $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(etat)
        .bind(s.engagement_id)
        .bind(&s.nature_code)
        .bind(s.du)
        .bind(s.au)
        .bind(s.heures_centiemes)
        .bind(s.quantite)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(ecriture_gelee)?;
        // Une modification après contrôle ramène l'état à « préparé ».
        if e.etat == "controle" {
            sqlx::query("UPDATE ent_rh_etat_payeur SET etat = 'prepare' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(etat)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "etat_ligne_saisie",
            None,
            Some(id),
            Some(&s.nature_code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(EtatPayeurLigneDto {
            id,
            engagement_id: s.engagement_id,
            nature_code: s.nature_code.clone(),
            du: s.du,
            au: s.au,
            heures_centiemes: s.heures_centiemes,
            quantite: s.quantite,
            origine: "saisie".into(),
        })
    }

    /// Contrôle un état (RHP-345) ; sans anomalie, il passe à « contrôlé ». Ne s'applique qu'à un état non arrêté.
    pub async fn rh_controler_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
    ) -> Result<Vec<ControleEtatDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_etat(&mut tx, etab, etat, true).await?;
        if matches!(e.etat.as_str(), "arrete" | "remis" | "accuse") {
            return Err(conflit("cet état est déjà arrêté"));
        }
        let anomalies = anomalies_etat(&mut tx, etab, &e).await?;
        if anomalies.is_empty() {
            sqlx::query("UPDATE ent_rh_etat_payeur SET etat = 'controle' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(etat)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(anomalies)
    }

    /// Arrête et signe l'état ★ (`rh.etat.arreter`) : exige un état contrôlé sans anomalie ; pose l'empreinte.
    pub async fn rh_arreter_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatPayeurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatArreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_etat(&mut tx, etab, etat, true).await?;
        if e.etat != "controle" {
            return Err(conflit("l'état doit être contrôlé avant d'être arrêté"));
        }
        // Le contenu a pu changer depuis le contrôle : on recontrôle au moment de signer.
        if !anomalies_etat(&mut tx, etab, &e).await?.is_empty() {
            return Err(conflit("des anomalies subsistent : recontrôler l'état"));
        }
        let lignes = lignes_de(&mut tx, etab, etat).await?;
        let empreinte = empreinte_contenu(e.payeur_id, e.mois, e.rang, &lignes);
        sqlx::query(
            "UPDATE ent_rh_etat_payeur SET etat = 'arrete', arrete_par_user_id = $3, arrete_le = $4, empreinte = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(etat)
        .bind(actor)
        .bind(maintenant)
        .bind(&empreinte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "etat_arrete",
            None,
            Some(etat),
            None,
            maintenant,
        )
        .await?;
        let l = charger_etat(&mut tx, etab, etat, false).await?;
        let dto = dto_etat(&mut tx, etab, l, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Remet l'état au payeur (`rh.etats.exporter`) ; l'accusé peut suivre (`rh_accuser_etat_a`).
    pub async fn rh_remettre_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        s: &RemettreEtatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatPayeurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_etat(&mut tx, etab, etat, true).await?;
        if e.etat != "arrete" {
            return Err(conflit("seul un état arrêté se remet"));
        }
        sqlx::query(
            "UPDATE ent_rh_etat_payeur SET etat = 'remis', remis_le = $3, remis_par_user_id = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(etat)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "etat_remis",
            None,
            Some(etat),
            None,
            maintenant,
        )
        .await?;
        if let Some(r) = s.accuse_ref.as_deref() {
            accuser(&mut tx, etab, actor, etat, r, maintenant).await?;
        }
        let l = charger_etat(&mut tx, etab, etat, false).await?;
        let dto = dto_etat(&mut tx, etab, l, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Enregistre l'accusé du payeur (`rh.etats.exporter`).
    pub async fn rh_accuser_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        s: &AccuserEtatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatPayeurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_etat(&mut tx, etab, etat, true).await?;
        if e.etat != "remis" {
            return Err(conflit("seul un état remis reçoit un accusé"));
        }
        accuser(&mut tx, etab, actor, etat, &s.accuse_ref, maintenant).await?;
        let l = charger_etat(&mut tx, etab, etat, false).await?;
        let dto = dto_etat(&mut tx, etab, l, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Ouvre un état rectificatif (RHP-348) : copie les lignes du dernier état du mois, rang + 1, lié à l'état rectifié.
    pub async fn rh_rectifier_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatPayeurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_etat(&mut tx, etab, etat, true).await?;
        if !matches!(e.etat.as_str(), "arrete" | "remis" | "accuse") {
            return Err(conflit(
                "seul un état arrêté se rectifie : modifier directement un état en préparation",
            ));
        }
        let dernier: i32 = sqlx::query_scalar(
            "SELECT max(rang) FROM ent_rh_etat_payeur WHERE etablissement_id = $1 AND payeur_id = $2 AND mois = $3",
        )
        .bind(etab)
        .bind(e.payeur_id)
        .bind(e.mois)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if e.rang != dernier {
            return Err(conflit(
                "un état rectificatif plus récent existe déjà pour ce mois",
            ));
        }
        if dernier >= 20 {
            return Err(refus("trop de rectificatifs pour ce mois"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_etat_payeur (id, etablissement_id, payeur_id, mois, rang, rectifie_id, etat, prepare_par_user_id, prepare_le) \
             VALUES ($1, $2, $3, $4, $5, $6, 'prepare', $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(e.payeur_id)
        .bind(e.mois)
        .bind(dernier + 1)
        .bind(etat)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_etat_payeur_ligne (id, etablissement_id, etat_id, engagement_id, nature_code, du, au, \
                    heures_centiemes, quantite, origine, source_id, cree_le) \
             SELECT gen_random_uuid(), etablissement_id, $3, engagement_id, nature_code, du, au, heures_centiemes, quantite, \
                    origine, source_id, $4 FROM ent_rh_etat_payeur_ligne WHERE etablissement_id = $1 AND etat_id = $2",
        )
        .bind(etab)
        .bind(etat)
        .bind(id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "etat_rectifie",
            None,
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let l = charger_etat(&mut tx, etab, id, false).await?;
        let dto = dto_etat(&mut tx, etab, l, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Supprime une ligne d'un état non arrêté (`rh.etats.exporter`).
    pub async fn rh_retirer_ligne_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_rh_etat_payeur_ligne WHERE etablissement_id = $1 AND id = $2 AND NOT EXISTS (SELECT 1 FROM ent_rh_etat_contestation c WHERE c.etablissement_id = $1 AND c.ligne_id = $2)")
            .bind(etab)
            .bind(ligne)
            .execute(&mut *tx)
            .await
            .map_err(ecriture_gelee)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Lit un état et ses lignes (`rh.etats.exporter` ou `rh.etat.arreter`).
    pub async fn rh_etat_payeur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatPayeurDto, EntDbError> {
        self.rh_etat_lire(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger_etat(&mut tx, etab, etat, false).await?;
        let dto = dto_etat(&mut tx, etab, l, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Tableau des états d'un mois, tous payeurs (RHP-349).
    pub async fn rh_etats_du_mois_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<EtatPayeurDto>, EntDbError> {
        self.rh_etat_lire(etab, actor, role).await?;
        verifier_mois(mois)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ls: Vec<LigneEtat> = sqlx::query_as(&format!(
            "{SELECT_ETAT} WHERE s.etablissement_id = $1 AND s.mois = $2 ORDER BY p.libelle, s.rang"
        ))
        .bind(etab)
        .bind(mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut r = Vec::new();
        for l in ls {
            r.push(dto_etat(&mut tx, etab, l, maintenant).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// États en retard à la date donnée (R-RH86) : identifiants des états non remis après le jour limite du mois suivant.
    pub async fn rh_etats_en_retard_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.rh_etat_lire(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ls: Vec<LigneEtat> = sqlx::query_as(&format!(
            "{SELECT_ETAT} WHERE s.etablissement_id = $1 AND s.etat IN ('prepare', 'controle', 'arrete') ORDER BY s.mois, s.id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let jour = domain_eleve::horloge::date_paris(maintenant);
        Ok(ls
            .into_iter()
            .filter(|l| jour > date_limite(l.mois, l.jour_limite))
            .map(|l| l.id)
            .collect())
    }

    /// Utilisateurs des agents concernés par un état en retard (RHP-366) : l'appelant les prévient. Réservé à la gestion.
    pub async fn rh_agents_etat_en_retard_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_etat(&mut tx, etab, etat, false).await?;
        if !matches!(e.etat.as_str(), "prepare" | "controle" | "arrete")
            || domain_eleve::horloge::date_paris(maintenant) <= date_limite(e.mois, e.jour_limite)
        {
            tx.commit().await.map_err(db)?;
            return Ok(Vec::new());
        }
        let l: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT p.user_id FROM ent_rh_etat_payeur_ligne l \
               JOIN ent_agent_engagement en ON en.etablissement_id = l.etablissement_id AND en.id = l.engagement_id \
               JOIN ent_agent a ON a.etablissement_id = en.etablissement_id AND a.id = en.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE l.etablissement_id = $1 AND l.etat_id = $2 AND p.user_id IS NOT NULL",
        )
        .bind(etab)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Mon état de service du mois, avant arrêté (RHP-365) : seulement les lignes de mes engagements, dernier état du mois.
    pub async fn rh_mon_etat_service_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        mois: NaiveDate,
    ) -> Result<Vec<MonEtatServiceDto>, EntDbError> {
        verifier_mois(mois)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etats: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (s.payeur_id) s.id, s.etat FROM ent_rh_etat_payeur s \
              WHERE s.etablissement_id = $1 AND s.mois = $2 \
                AND EXISTS (SELECT 1 FROM ent_rh_etat_payeur_ligne l \
                       JOIN ent_agent_engagement en ON en.etablissement_id = l.etablissement_id AND en.id = l.engagement_id \
                       JOIN ent_agent a ON a.etablissement_id = en.etablissement_id AND a.id = en.agent_id \
                       JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                      WHERE l.etablissement_id = s.etablissement_id AND l.etat_id = s.id AND p.user_id = $3) \
              ORDER BY s.payeur_id, s.rang DESC",
        )
        .bind(etab)
        .bind(mois)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut r = Vec::new();
        for (id, etat) in etats {
            let l: Vec<(Uuid, Uuid, String, NaiveDate, NaiveDate, Option<i64>, Option<i64>, String)> = sqlx::query_as(
                "SELECT l.id, l.engagement_id, l.nature_code, l.du, l.au, l.heures_centiemes, l.quantite, l.origine \
                   FROM ent_rh_etat_payeur_ligne l \
                   JOIN ent_agent_engagement en ON en.etablissement_id = l.etablissement_id AND en.id = l.engagement_id \
                   JOIN ent_agent a ON a.etablissement_id = en.etablissement_id AND a.id = en.agent_id \
                   JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                  WHERE l.etablissement_id = $1 AND l.etat_id = $2 AND p.user_id = $3 ORDER BY l.du, l.id",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            r.push(MonEtatServiceDto {
                etat_id: id,
                mois,
                etat,
                lignes: l
                    .into_iter()
                    .map(
                        |(
                            id,
                            engagement_id,
                            nature_code,
                            du,
                            au,
                            heures_centiemes,
                            quantite,
                            origine,
                        )| EtatPayeurLigneDto {
                            id,
                            engagement_id,
                            nature_code,
                            du,
                            au,
                            heures_centiemes,
                            quantite,
                            origine,
                        },
                    )
                    .collect(),
            });
        }
        tx.commit().await.map_err(db)?;
        if r.is_empty() {
            return Err(introuvable());
        }
        Ok(r)
    }

    /// L'agent conteste son état avant arrêté (RHP-365, CRH-107).
    pub async fn rh_contester_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        etat: Uuid,
        s: &ContesterEtatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ContestationEtatDto, EntDbError> {
        let objet = s.objet.trim();
        if objet.chars().count() < 3
            || objet.chars().count() > 300
            || objet.chars().any(char::is_control)
        {
            return Err(refus("objet de la contestation de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_etat(&mut tx, etab, etat, false).await?;
        // L'agent ne conteste que ce qui le concerne : son état doit comporter au moins une de ses lignes (ou la ligne visée).
        let concerne: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_rh_etat_payeur_ligne l \
               JOIN ent_agent_engagement en ON en.etablissement_id = l.etablissement_id AND en.id = l.engagement_id \
               JOIN ent_agent a ON a.etablissement_id = en.etablissement_id AND a.id = en.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE l.etablissement_id = $1 AND l.etat_id = $2 AND p.user_id = $3 AND ($4::uuid IS NULL OR l.id = $4) LIMIT 1",
        )
        .bind(etab)
        .bind(etat)
        .bind(actor)
        .bind(s.ligne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if concerne.is_none() {
            return Err(introuvable());
        }
        if matches!(e.etat.as_str(), "arrete" | "remis" | "accuse") {
            return Err(conflit(
                "l'état est arrêté : demander un état rectificatif à la gestion",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_etat_contestation (id, etablissement_id, etat_id, ligne_id, par_user_id, objet, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(etat)
        .bind(s.ligne_id)
        .bind(actor)
        .bind(objet)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "etat_conteste",
            None,
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ContestationEtatDto {
            id,
            etat_id: etat,
            ligne_id: s.ligne_id,
            objet: objet.to_string(),
            traitee: false,
            reponse: None,
        })
    }

    /// Contestations non traitées d'un état (`rh.etats.exporter`).
    pub async fn rh_contestations_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
    ) -> Result<Vec<ContestationEtatDto>, EntDbError> {
        self.rh_etat_lire(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Option<Uuid>, String, bool, Option<String>)> = sqlx::query_as(
            "SELECT id, ligne_id, objet, traitee_le IS NOT NULL, reponse FROM ent_rh_etat_contestation \
              WHERE etablissement_id = $1 AND etat_id = $2 ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, ligne_id, objet, traitee, reponse)| ContestationEtatDto {
                    id,
                    etat_id: etat,
                    ligne_id,
                    objet,
                    traitee,
                    reponse,
                },
            )
            .collect())
    }

    /// Répond à une contestation (`rh.etats.exporter`).
    pub async fn rh_traiter_contestation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contestation: Uuid,
        s: &TraiterContestationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEtatsExporter)
            .await?;
        let reponse = s.reponse.trim();
        if reponse.chars().count() < 3
            || reponse.chars().count() > 300
            || reponse.chars().any(char::is_control)
        {
            return Err(refus("réponse de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rh_etat_contestation SET traitee_par_user_id = $3, traitee_le = $4, reponse = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND traitee_le IS NULL",
        )
        .bind(etab)
        .bind(contestation)
        .bind(actor)
        .bind(maintenant)
        .bind(reponse)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("contestation introuvable ou déjà traitée"));
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "etat_conteste_traite",
            None,
            Some(contestation),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

async fn accuser(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    etat: Uuid,
    reference: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let r = reference.trim();
    if r.is_empty() || r.chars().count() > 80 || r.chars().any(char::is_control) {
        return Err(refus("référence d'accusé de 1 à 80 caractères"));
    }
    sqlx::query("UPDATE ent_rh_etat_payeur SET etat = 'accuse', accuse_le = $3, accuse_ref = $4 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(etat)
        .bind(maintenant)
        .bind(r)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    journaliser_detail(
        conn,
        etab,
        actor,
        "etat_accuse",
        None,
        Some(etat),
        None,
        maintenant,
    )
    .await
}

/// Anomalies d'un état (RHP-345) : `etat_vide`, `engagement_sans_regime` (régime « suivi + état » confirmé absent à la date de
/// la ligne), `contrat_echu` (engagement terminé avant le mois), `ecart_mois_precedent` (engagement avec du service fait le mois
/// précédent chez ce payeur et plus rien ce mois-ci).
async fn anomalies_etat(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &LigneEtat,
) -> Result<Vec<ControleEtatDto>, EntDbError> {
    let mut r = Vec::new();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_rh_etat_payeur_ligne WHERE etablissement_id = $1 AND etat_id = $2")
        .bind(etab)
        .bind(e.id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if n == 0 {
        r.push(ControleEtatDto {
            code: "etat_vide".into(),
            engagement_id: None,
        });
    }
    let sans_regime: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT l.engagement_id FROM ent_rh_etat_payeur_ligne l \
           JOIN ent_rh_payeur_externe p ON p.etablissement_id = l.etablissement_id AND p.id = $3 \
          WHERE l.etablissement_id = $1 AND l.etat_id = $2 AND NOT EXISTS ( \
                SELECT 1 FROM ent_rh_regime_engagement r WHERE r.etablissement_id = l.etablissement_id \
                   AND r.engagement_id = l.engagement_id AND r.etat = 'confirme' AND r.traitement = 'suivi_etat' \
                   AND r.payeur_type = p.nature AND daterange(r.du, r.au, '[]') && daterange(l.du, l.au, '[]')) \
          ORDER BY 1",
    )
    .bind(etab)
    .bind(e.id)
    .bind(e.payeur_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    r.extend(sans_regime.into_iter().map(|g| ControleEtatDto {
        code: "engagement_sans_regime".into(),
        engagement_id: Some(g),
    }));
    let echus: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT l.engagement_id FROM ent_rh_etat_payeur_ligne l \
           JOIN ent_agent_engagement en ON en.etablissement_id = l.etablissement_id AND en.id = l.engagement_id \
          WHERE l.etablissement_id = $1 AND l.etat_id = $2 AND en.au IS NOT NULL AND en.au < $3 ORDER BY 1",
    )
    .bind(etab)
    .bind(e.id)
    .bind(e.mois)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    r.extend(echus.into_iter().map(|g| ControleEtatDto {
        code: "contrat_echu".into(),
        engagement_id: Some(g),
    }));
    let disparus: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT pl.engagement_id FROM ent_rh_etat_payeur ps \
           JOIN ent_rh_etat_payeur_ligne pl ON pl.etablissement_id = ps.etablissement_id AND pl.etat_id = ps.id \
          WHERE ps.etablissement_id = $1 AND ps.payeur_id = $2 \
            AND ps.mois = ($3::date - interval '1 month')::date AND ps.etat IN ('arrete', 'remis', 'accuse') \
            AND pl.nature_code = 'service_fait' \
            AND NOT EXISTS (SELECT 1 FROM ent_rh_etat_payeur_ligne l WHERE l.etablissement_id = $1 AND l.etat_id = $4 \
                  AND l.engagement_id = pl.engagement_id) \
            AND EXISTS (SELECT 1 FROM ent_agent_engagement en WHERE en.etablissement_id = $1 AND en.id = pl.engagement_id \
                  AND (en.au IS NULL OR en.au >= $3)) \
          ORDER BY 1",
    )
    .bind(etab)
    .bind(e.payeur_id)
    .bind(e.mois)
    .bind(e.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    r.extend(disparus.into_iter().map(|g| ControleEtatDto {
        code: "ecart_mois_precedent".into(),
        engagement_id: Some(g),
    }));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(n: &str, h: Option<i64>) -> EtatPayeurLigneDto {
        EtatPayeurLigneDto {
            id: Uuid::new_v4(),
            engagement_id: Uuid::nil(),
            nature_code: n.into(),
            du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            au: NaiveDate::from_ymd_opt(2026, 9, 30).unwrap(),
            heures_centiemes: h,
            quantite: None,
            origine: "saisie".into(),
        }
    }

    #[test]
    fn date_limite_est_dans_le_mois_suivant() {
        let m = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(
            date_limite(m, 5),
            NaiveDate::from_ymd_opt(2027, 1, 5).unwrap()
        );
        assert_eq!(
            mois_suivant(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()),
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
        );
    }

    #[test]
    fn empreinte_stable_et_sensible() {
        let p = Uuid::nil();
        let m = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        let a = ligne("service_fait", Some(15_000));
        let b = ligne("absence", None);
        let e1 = empreinte_contenu(p, m, 0, &[a.clone(), b.clone()]);
        // L'ordre des lignes ne change pas l'empreinte ; le contenu, le rang ou le mois la changent.
        assert_eq!(e1, empreinte_contenu(p, m, 0, &[b.clone(), a.clone()]));
        assert_eq!(e1.len(), 64);
        assert_ne!(e1, empreinte_contenu(p, m, 1, &[a.clone(), b.clone()]));
        assert_ne!(
            e1,
            empreinte_contenu(p, m, 0, &[a, ligne("absence", Some(1))])
        );
    }

    #[test]
    fn aucune_nature_medicale() {
        for n in NATURES_LIGNE {
            assert!(
                !n.contains("maladie")
                    && !n.contains("sante")
                    && !n.contains("arret")
                    && !n.contains("maternite"),
                "{n}"
            );
        }
    }
}
