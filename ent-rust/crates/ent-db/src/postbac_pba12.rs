//! Socle 51, lot PBA12-M1 : **taxe d'apprentissage** (habilitation annuelle, versements annoncés puis reçus) et **participation de
//! l'UFA au conseil de perfectionnement** du CFA partenaire (réunions, participants, présence). Valable quel que soit le modèle
//! (L6241-5) ; les parties M2 de PBA12 (Qualiopi, BPF, SIFA) ne sont pas dans ce lot (Q-PBA1).
//!
//! * R-PBA38 : **aucune donnée d'apprenant** dans ces tables ni dans leurs retours.
//! * Droit : `postbac.unites` (administration d'établissement, aucun rôle par défaut).
//! * L'habilitation n'avance que dans un sens (à déposer, déposée, habilitée ou refusée) ; un versement annoncé ne se réécrit pas, sa
//!   réception se pose une fois, l'écart entre l'annoncé et le reçu est **montré**, jamais corrigé en silence.

use crate::facturation_comptes::siret_valide;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

pub const QUALITES_PARTICIPANT: [&str; 4] =
    ["representant_ufa", "enseignant", "direction", "autre"];
pub const PRESENCES: [&str; 3] = ["present", "excuse", "absent"];

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct HabilitationTaxe {
    pub id: Uuid,
    pub campagne: i16,
    pub statut: String,
    pub deposee_le: Option<NaiveDate>,
    pub decision_le: Option<NaiveDate>,
    pub reference: Option<String>,
    pub preuve_objet_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NouveauVersement {
    pub campagne: i16,
    pub verseur_libelle: String,
    pub verseur_siret: Option<String>,
    pub unite_id: Option<Uuid>,
    pub montant_centimes: i64,
    pub annonce_le: NaiveDate,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct VersementTaxe {
    pub id: Uuid,
    pub campagne: i16,
    pub verseur_libelle: String,
    pub verseur_siret: Option<String>,
    pub unite_id: Option<Uuid>,
    pub montant_annonce_centimes: i64,
    pub annonce_le: NaiveDate,
    pub reference: Option<String>,
    pub recu_le: Option<NaiveDate>,
    pub montant_recu_centimes: Option<i64>,
}

impl VersementTaxe {
    /// Reçu moins annoncé ; `None` tant que le versement n'est pas reçu.
    pub fn ecart_centimes(&self) -> Option<i64> {
        self.montant_recu_centimes
            .map(|r| r - self.montant_annonce_centimes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BilanTaxe {
    pub campagne: i16,
    pub annonce_centimes: i64,
    /// Total annoncé des versements déjà reçus et total reçu : l'écart est la différence des deux.
    pub annonce_recus_centimes: i64,
    pub recu_centimes: i64,
    pub en_attente: i64,
    pub en_attente_centimes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ReunionPerfectionnement {
    pub id: Uuid,
    pub cfa_partenaire_id: Uuid,
    pub reunion_le: NaiveDate,
    pub objet: String,
    pub compte_rendu_objet_id: Option<Uuid>,
    pub instance_id: Option<Uuid>,
    pub annulee_le: Option<NaiveDate>,
    pub participants: i64,
    pub presents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ParticipantPerfectionnement {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub qualite: String,
    pub presence: String,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
            conflit("cet enregistrement existe déjà")
        }
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => {
            refus("valeur refusée (format, montant ou dates)")
        }
        sqlx::Error::Database(d)
            if d.message().contains("ne se ")
                || d.message().contains("définitive")
                || d.message().contains("déjà") =>
        {
            conflit("enregistrement figé : cette étape est déjà passée")
        }
        _ => db(e),
    }
}

fn texte(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

fn facultatif(
    v: &Option<String>,
    max: usize,
    msg: &'static str,
) -> Result<Option<String>, EntDbError> {
    match v.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(t) if t.chars().count() <= max => Ok(Some(t.to_string())),
        Some(_) => Err(refus(msg)),
    }
}

fn campagne_valide(c: i16) -> Result<(), EntDbError> {
    if (2024..=2100).contains(&c) {
        Ok(())
    } else {
        Err(refus("campagne invalide (année de 2024 à 2100)"))
    }
}

impl PgEnt {
    async fn qualite_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacUnites)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ───────────── Taxe d'apprentissage ─────────────

    /// Ouvre la campagne d'une année (état « à déposer »). Une seule par année.
    pub async fn taxe_habilitation_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: i16,
    ) -> Result<Uuid, EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        campagne_valide(campagne)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_taxe_apprentissage_habilitation (id, etablissement_id, campagne, cree_par_user_id) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(etab)
            .bind(campagne)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("cette campagne est déjà ouverte"),
                _ => erreur_ecriture(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Enregistre le dépôt de la demande d'habilitation (état « déposée »).
    pub async fn taxe_habilitation_deposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: i16,
        deposee_le: NaiveDate,
        reference: Option<String>,
        preuve_objet: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let reference = facultatif(
            &reference,
            80,
            "référence trop longue (80 caractères au plus)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_taxe_apprentissage_habilitation SET statut = 'deposee', deposee_le = $3, reference = $4, preuve_objet_id = $5, deposee_par_user_id = $6 \
             WHERE etablissement_id = $1 AND campagne = $2 AND statut = 'a_deposer'",
        )
        .bind(etab)
        .bind(campagne)
        .bind(deposee_le)
        .bind(reference)
        .bind(preuve_objet)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(self
                .etat_habilitation_refus(&mut tx, etab, campagne, "a_deposer")
                .await);
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Enregistre la décision (habilitée ou refusée), jamais avant le dépôt, jamais deux fois.
    pub async fn taxe_habilitation_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: i16,
        habilitee: bool,
        decision_le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_taxe_apprentissage_habilitation SET statut = $3, decision_le = $4, decide_par_user_id = $5 \
             WHERE etablissement_id = $1 AND campagne = $2 AND statut = 'deposee'",
        )
        .bind(etab)
        .bind(campagne)
        .bind(if habilitee { "habilitee" } else { "refusee" })
        .bind(decision_le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(self
                .etat_habilitation_refus(&mut tx, etab, campagne, "deposee")
                .await);
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn etat_habilitation_refus(
        &self,
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        campagne: i16,
        attendu: &str,
    ) -> EntDbError {
        let r: Result<Option<(String,)>, _> =
            sqlx::query_as("SELECT statut FROM ent_taxe_apprentissage_habilitation WHERE etablissement_id = $1 AND campagne = $2")
                .bind(etab)
                .bind(campagne)
                .fetch_optional(&mut **tx)
                .await;
        match r {
            Ok(None) => introuvable(),
            Ok(Some((s,))) if s != attendu => {
                conflit("l'habilitation n'est pas dans l'état attendu pour cette étape")
            }
            Ok(Some(_)) => conflit("étape déjà enregistrée"),
            Err(e) => db(e),
        }
    }

    pub async fn taxe_habilitations(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<HabilitationTaxe>, EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, HabilitationTaxe>(
            "SELECT id, campagne, statut, deposee_le, decision_le, reference, preuve_objet_id \
             FROM ent_taxe_apprentissage_habilitation WHERE etablissement_id = $1 ORDER BY campagne DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Annonce un versement. Refusé si la campagne est refusée ; le verseur est une entreprise (jamais un apprenant).
    pub async fn taxe_versement_annoncer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouveauVersement,
    ) -> Result<Uuid, EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        campagne_valide(n.campagne)?;
        let verseur = texte(
            &n.verseur_libelle,
            200,
            "verseur requis (200 caractères au plus)",
        )?;
        let siret = facultatif(&n.verseur_siret, 14, "SIRET invalide")?;
        if let Some(s) = &siret {
            if !siret_valide(s) {
                return Err(refus("SIRET invalide (14 chiffres, clé de Luhn)"));
            }
        }
        if n.montant_centimes <= 0 || n.montant_centimes >= 100_000_000_000 {
            return Err(refus("montant invalide (strictement positif)"));
        }
        let reference = facultatif(
            &n.reference,
            80,
            "référence trop longue (80 caractères au plus)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let statut: Option<(String,)> =
            sqlx::query_as("SELECT statut FROM ent_taxe_apprentissage_habilitation WHERE etablissement_id = $1 AND campagne = $2")
                .bind(etab)
                .bind(n.campagne)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        match statut {
            None => return Err(refus("ouvrir d'abord la campagne de cette année")),
            Some((s,)) if s == "refusee" => {
                return Err(refus(
                    "l'habilitation de cette campagne est refusée : aucun versement à annoncer",
                ))
            }
            Some(_) => {}
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_taxe_apprentissage_versement (id, etablissement_id, campagne, verseur_libelle, verseur_siret, unite_id, \
             montant_annonce_centimes, annonce_le, reference, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.campagne)
        .bind(verseur)
        .bind(siret)
        .bind(n.unite_id)
        .bind(n.montant_centimes)
        .bind(n.annonce_le)
        .bind(reference)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce versement est déjà annoncé (même verseur et même référence)"),
            _ => erreur_ecriture(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Pose la réception d'un versement, une seule fois. Un montant reçu différent de l'annoncé est accepté et montré (écart).
    pub async fn taxe_versement_recevoir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        versement: Uuid,
        recu_le: NaiveDate,
        montant_centimes: i64,
    ) -> Result<(), EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        if montant_centimes <= 0 || montant_centimes >= 100_000_000_000 {
            return Err(refus("montant invalide (strictement positif)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_taxe_apprentissage_versement SET recu_le = $3, montant_recu_centimes = $4, recu_par_user_id = $5 \
             WHERE etablissement_id = $1 AND id = $2 AND recu_le IS NULL",
        )
        .bind(etab)
        .bind(versement)
        .bind(recu_le)
        .bind(montant_centimes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?
        .rows_affected();
        if n == 0 {
            let (existe,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_taxe_apprentissage_versement WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(versement)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            return Err(if existe {
                conflit("versement déjà reçu")
            } else {
                introuvable()
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn taxe_versements(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: i16,
    ) -> Result<Vec<VersementTaxe>, EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, VersementTaxe>(
            "SELECT id, campagne, verseur_libelle, verseur_siret, unite_id, montant_annonce_centimes, annonce_le, reference, recu_le, \
             montant_recu_centimes FROM ent_taxe_apprentissage_versement WHERE etablissement_id = $1 AND campagne = $2 \
             ORDER BY annonce_le, id",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Bilan d'une campagne : annoncé, reçu (avec l'annoncé correspondant), en attente.
    pub async fn taxe_bilan(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: i16,
    ) -> Result<BilanTaxe, EntDbError> {
        let v = self.taxe_versements(etab, acteur, role, campagne).await?;
        let mut b = BilanTaxe {
            campagne,
            annonce_centimes: 0,
            annonce_recus_centimes: 0,
            recu_centimes: 0,
            en_attente: 0,
            en_attente_centimes: 0,
        };
        for x in &v {
            b.annonce_centimes += x.montant_annonce_centimes;
            match x.montant_recu_centimes {
                Some(r) => {
                    b.annonce_recus_centimes += x.montant_annonce_centimes;
                    b.recu_centimes += r;
                }
                None => {
                    b.en_attente += 1;
                    b.en_attente_centimes += x.montant_annonce_centimes;
                }
            }
        }
        Ok(b)
    }

    // ───────────── Conseil de perfectionnement du CFA partenaire ─────────────

    /// Crée une réunion du conseil de perfectionnement d'un CFA partenaire **qui a une UFA de l'établissement pour partenaire** (M1).
    pub async fn perfectionnement_reunion_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cfa: Uuid,
        reunion_le: NaiveDate,
        objet: &str,
        instance: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let objet = texte(objet, 300, "objet requis (300 caractères au plus)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (lie,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_cfa_partenaire c WHERE c.etablissement_id = $1 AND c.id = $2 AND c.archive_le IS NULL \
               AND EXISTS (SELECT 1 FROM ent_postbac_unite u WHERE u.etablissement_id = $1 AND u.cfa_partenaire_id = c.id AND u.nature = 'ufa'))",
        )
        .bind(etab)
        .bind(cfa)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !lie {
            return Err(refus(
                "ce CFA n'est pas un CFA partenaire actif d'une UFA de l'établissement",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_perfectionnement_reunion (id, etablissement_id, cfa_partenaire_id, reunion_le, objet, instance_id, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(cfa)
        .bind(reunion_le)
        .bind(objet)
        .bind(instance)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Complète une réunion non annulée : objet, pièce du compte rendu.
    pub async fn perfectionnement_reunion_completer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
        objet: &str,
        compte_rendu_objet: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let objet = texte(objet, 300, "objet requis (300 caractères au plus)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_perfectionnement_reunion SET objet = $3, compte_rendu_objet_id = COALESCE($4, compte_rendu_objet_id) \
             WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL",
        )
        .bind(etab)
        .bind(reunion)
        .bind(objet)
        .bind(compte_rendu_objet)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(self.reunion_refus(&mut tx, etab, reunion).await);
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn perfectionnement_reunion_annuler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
        le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_perfectionnement_reunion SET annulee_le = $3, annulee_par_user_id = $4 WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL")
            .bind(etab)
            .bind(reunion)
            .bind(le)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?
            .rows_affected();
        if n == 0 {
            return Err(self.reunion_refus(&mut tx, etab, reunion).await);
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn reunion_refus(
        &self,
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        reunion: Uuid,
    ) -> EntDbError {
        let r: Result<Option<(bool,)>, _> = sqlx::query_as(
            "SELECT annulee_le IS NOT NULL FROM ent_perfectionnement_reunion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(reunion)
        .fetch_optional(&mut **tx)
        .await;
        match r {
            Ok(None) => introuvable(),
            Ok(Some(_)) => conflit("réunion annulée"),
            Err(e) => db(e),
        }
    }

    /// Convoque un personnel de l'établissement à une réunion non annulée (une fois par réunion).
    pub async fn perfectionnement_convoquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
        personne: Uuid,
        qualite: &str,
    ) -> Result<(), EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        if !QUALITES_PARTICIPANT.contains(&qualite) {
            return Err(refus(
                "qualité inconnue (représentant de l'UFA, enseignant, direction, autre)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (ouverte,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_perfectionnement_reunion WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL)",
        )
        .bind(etab)
        .bind(reunion)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ouverte {
            return Err(self.reunion_refus(&mut tx, etab, reunion).await);
        }
        // R-PBA38 : un membre du personnel (fiche agent), jamais un apprenant. Un personnel parent d'élève reste convocable.
        let (eligible,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_personne p WHERE p.etablissement_id = $1 AND p.id = $2 AND p.eleve_id IS NULL \
               AND p.fusionnee_dans IS NULL AND EXISTS (SELECT 1 FROM ent_agent a WHERE a.etablissement_id = p.etablissement_id \
               AND a.personne_id = p.id AND a.fusionne_dans_agent_id IS NULL))",
        )
        .bind(etab)
        .bind(personne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !eligible {
            return Err(refus(
                "cette personne ne peut pas être convoquée (personnel de l'établissement attendu)",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_perfectionnement_participant (etablissement_id, reunion_id, personne_id, qualite, cree_par_user_id) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(etab)
        .bind(reunion)
        .bind(personne)
        .bind(qualite)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("cette personne est déjà convoquée"),
            _ => erreur_ecriture(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Convoque d'un geste les membres en exercice, à la date de la réunion, de l'instance du socle 46 rattachée à la réunion.
    /// Les personnes déjà convoquées ou non convocables (apprenant, personne sans fiche de personnel) sont ignorées et comptées. Rend
    /// (convoquées, ignorées).
    pub async fn perfectionnement_convoquer_instance(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
        qualite: &str,
    ) -> Result<(usize, usize), EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        if !QUALITES_PARTICIPANT.contains(&qualite) {
            return Err(refus(
                "qualité inconnue (représentant de l'UFA, enseignant, direction, autre)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Option<Uuid>, NaiveDate, bool)> = sqlx::query_as(
            "SELECT instance_id, reunion_le, annulee_le IS NOT NULL FROM ent_perfectionnement_reunion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(reunion)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (instance, le, annulee) = r.ok_or_else(introuvable)?;
        if annulee {
            return Err(conflit("réunion annulée"));
        }
        let instance =
            instance.ok_or_else(|| refus("cette réunion n'est rattachée à aucune instance"))?;
        let composition = self.instances_composition(etab, instance, le).await?;
        let mut vus: Vec<Uuid> = Vec::new();
        let (mut convoquees, mut ignorees) = (0usize, 0usize);
        for p in composition.lignes.iter().filter_map(|l| l.personne_id) {
            if vus.contains(&p) {
                continue;
            }
            vus.push(p);
            match self
                .perfectionnement_convoquer(etab, acteur, role, reunion, p, qualite)
                .await
            {
                Ok(()) => convoquees += 1,
                Err(EntDbError::Forbidden) => return Err(EntDbError::Forbidden),
                Err(_) => ignorees += 1,
            }
        }
        Ok((convoquees, ignorees))
    }

    /// Note la présence d'un participant (présent, excusé, absent) ; modifiable tant que la réunion n'est pas annulée.
    pub async fn perfectionnement_presence(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
        personne: Uuid,
        presence: &str,
    ) -> Result<(), EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        if !PRESENCES.contains(&presence) {
            return Err(refus("présence inconnue (présent, excusé, absent)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_perfectionnement_participant p SET presence = $4 FROM ent_perfectionnement_reunion r \
             WHERE p.etablissement_id = $1 AND p.reunion_id = $2 AND p.personne_id = $3 \
               AND r.etablissement_id = p.etablissement_id AND r.id = p.reunion_id AND r.annulee_le IS NULL",
        )
        .bind(etab)
        .bind(reunion)
        .bind(personne)
        .bind(presence)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn perfectionnement_reunions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cfa: Option<Uuid>,
    ) -> Result<Vec<ReunionPerfectionnement>, EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, ReunionPerfectionnement>(
            "SELECT r.id, r.cfa_partenaire_id, r.reunion_le, r.objet, r.compte_rendu_objet_id, r.instance_id, r.annulee_le, \
                    count(p.personne_id) AS participants, count(p.personne_id) FILTER (WHERE p.presence = 'present') AS presents \
             FROM ent_perfectionnement_reunion r \
             LEFT JOIN ent_perfectionnement_participant p ON p.etablissement_id = r.etablissement_id AND p.reunion_id = r.id \
             WHERE r.etablissement_id = $1 AND ($2::uuid IS NULL OR r.cfa_partenaire_id = $2) \
             GROUP BY r.id ORDER BY r.reunion_le DESC, r.id",
        )
        .bind(etab)
        .bind(cfa)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn perfectionnement_participants(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
    ) -> Result<Vec<ParticipantPerfectionnement>, EntDbError> {
        self.qualite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, ParticipantPerfectionnement>(
            "SELECT p.personne_id, pe.nom, pe.prenom, p.qualite, p.presence FROM ent_perfectionnement_participant p \
             JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id \
             WHERE p.etablissement_id = $1 AND p.reunion_id = $2 ORDER BY pe.nom, pe.prenom, p.personne_id",
        )
        .bind(etab)
        .bind(reunion)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}
