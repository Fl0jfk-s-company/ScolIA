//! **Lots d'élimination** (socle 27, lot G7 ; `27_RGPD_ARCHIVES.md` §8.4, RGP-261 à RGP-270).
//!
//! Le moteur **propose** ; une personne **valide** ; le visa, quand la règle l'exige, **autorise** ; l'exécution
//! (lot G8) n'est jamais lancée d'ici. Ce module s'arrête au lot prêt à l'exécution et expose la garde
//! [`PgEnt::conservation_lot_executable`], que G8 consultera.
//!
//! * **Proposition** : seulement pour une catégorie dont une règle est **validée** (R-RG1), au sort final
//!   destruction, tri ou conservation définitive ; objets en conservation intermédiaire dont le sort est échu ;
//!   les objets **gelés** (27, discipline) ou visés par une demande de droit ouverte n'y entrent pas ; un seul lot ouvert par catégorie.
//! * **Échantillon** (RGP-262) : tiré par une graine notée, reproductible ; l'ouvrir est une lecture sensible,
//!   **tracée avant d'être servie** (R-RG8), et fait passer le lot en relecture.
//! * **Validation** (RGP-264) : droit `conservation.lots.valider`, après ouverture de l'échantillon ; **deux
//!   personnes distinctes** (fiches, pas seulement comptes) pour détruire des dossiers d'élèves (R-RG7).
//! * **Visa** (RGP-266) : sans référence de visa, un lot soumis à visa ne s'exécute pas (R-RG6) ; garde aussi en
//!   base (trigger).
//! * Chaque transition écrit le journal en ajout seul dans la même transaction (R-RG40).
//!
//! Limite : le **bordereau** PDF et tableur (RGP-265) n'est pas généré ici ; [`PgEnt::conservation_bordereau`]
//! fournit les données (catégorie, règle, volumes, dates) sans aucun nom.

use crate::conservation::categorie;
use crate::conservation_moteur::blocage_sort_final;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::Action;
use serde::Serialize;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn motif_ok(m: &str) -> bool {
    (3..=500).contains(&m.trim().chars().count())
}

/// Au plus ce nombre d'objets par lot : un lot se relit.
pub const OBJETS_PAR_LOT_MAX: i64 = 5000;

#[derive(Clone, Debug, Serialize)]
pub struct LotVue {
    pub id: Uuid,
    pub categorie: String,
    pub regle_version: i32,
    pub sort_final: String,
    pub visa_exige: bool,
    pub validations_requises: i16,
    pub validations_faites: i64,
    pub etat: String,
    pub objets: i64,
    pub objets_retires: i64,
    pub jour_de_reference: NaiveDate,
}

#[derive(Clone, Debug, Serialize)]
pub struct ObjetEchantillon {
    pub objet_type: String,
    pub objet_id: Uuid,
}

/// Données du bordereau d'élimination : jamais un nom, jamais un contenu.
#[derive(Clone, Debug, Serialize)]
pub struct BordereauDonnees {
    pub lot_id: Uuid,
    pub categorie: String,
    pub libelle: String,
    pub source: String,
    pub regle_version: i32,
    pub sort_final: String,
    pub objets: i64,
    pub premier_fait_le: Option<NaiveDate>,
    pub dernier_fait_le: Option<NaiveDate>,
}

const COL_LOT: &str = "l.id, l.categorie_code, l.regle_version, l.sort_final, l.visa_exige, l.validations_requises, \
    l.etat, l.jour_de_reference, \
    (SELECT count(*) FROM cons_lot_validation v WHERE v.etablissement_id = l.etablissement_id AND v.lot_id = l.id) AS vf, \
    (SELECT count(*) FROM cons_lot_objet o WHERE o.etablissement_id = l.etablissement_id AND o.lot_id = l.id \
        AND o.retire_le IS NULL) AS n, \
    (SELECT count(*) FROM cons_lot_objet o WHERE o.etablissement_id = l.etablissement_id AND o.lot_id = l.id \
        AND o.retire_le IS NOT NULL) AS nr";

fn lot_de(r: &sqlx::postgres::PgRow) -> Result<LotVue, EntDbError> {
    Ok(LotVue {
        id: r.try_get("id").map_err(db)?,
        categorie: r.try_get("categorie_code").map_err(db)?,
        regle_version: r.try_get("regle_version").map_err(db)?,
        sort_final: r.try_get("sort_final").map_err(db)?,
        visa_exige: r.try_get("visa_exige").map_err(db)?,
        validations_requises: r.try_get("validations_requises").map_err(db)?,
        validations_faites: r.try_get("vf").map_err(db)?,
        etat: r.try_get("etat").map_err(db)?,
        objets: r.try_get("n").map_err(db)?,
        objets_retires: r.try_get("nr").map_err(db)?,
        jour_de_reference: r.try_get("jour_de_reference").map_err(db)?,
    })
}

async fn lire_lot(
    c: &mut PgConnection,
    etab: Uuid,
    lot: Uuid,
    verrou: bool,
) -> Result<LotVue, EntDbError> {
    let sql = format!(
        "SELECT {COL_LOT} FROM cons_lot l WHERE l.etablissement_id = $1 AND l.id = $2{}",
        if verrou { " FOR UPDATE OF l" } else { "" }
    );
    let r = sqlx::query(&sql)
        .bind(etab)
        .bind(lot)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
    lot_de(&r)
}

async fn journaliser(
    c: &mut PgConnection,
    etab: Uuid,
    lot: Uuid,
    evenement: &str,
    par: Option<(Uuid, &str)>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO cons_lot_journal (id, etablissement_id, lot_id, evenement, par_compte_id, par_role)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(lot)
    .bind(evenement)
    .bind(par.map(|p| p.0))
    .bind(par.map(|p| p.1))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

/// Retour d'un objet à l'utilité courante : il sort des lots non exécutés (tracé au journal du lot), même
/// déjà validés. `categorie` à `None` : toutes les catégories.
pub(crate) async fn retirer_des_lots_ouverts(
    c: &mut PgConnection,
    etab: Uuid,
    categorie: Option<&str>,
    objet_type: &str,
    objet_id: Uuid,
    par: Option<(Uuid, &str)>,
    motif: &str,
) -> Result<(), EntDbError> {
    let lots: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE cons_lot_objet o SET retire_motif = $5, retire_par_compte_id = $6, retire_le = now()
           FROM cons_lot l
          WHERE o.etablissement_id = $1 AND l.etablissement_id = o.etablissement_id AND l.id = o.lot_id
            AND o.objet_type = $2 AND o.objet_id = $3 AND o.retire_le IS NULL AND o.resultat IS NULL
            AND l.etat NOT IN ('execute', 'annule') AND ($4::text IS NULL OR l.categorie_code = $4)
          RETURNING o.lot_id",
    )
    .bind(etab)
    .bind(objet_type)
    .bind(objet_id)
    .bind(categorie)
    .bind(motif.trim())
    .bind(par.map(|p| p.0))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for lot in lots {
        journaliser(c, etab, lot, "objet_retire", par).await?;
    }
    Ok(())
}

impl PgEnt {
    /// RGP-261 — propose un lot (appel système : la tâche des fenêtres de juillet et de janvier, S-544).
    pub async fn conservation_proposer_lot_systeme(
        &self,
        etab: Uuid,
        categorie_code: &str,
        jour: NaiveDate,
    ) -> Result<Option<LotVue>, EntDbError> {
        self.proposer_lot(etab, categorie_code, jour, None).await
    }

    /// RGP-261 — propose un lot à la demande d'une personne (droit `conservation.lots.proposer`).
    pub async fn conservation_proposer_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        categorie_code: &str,
        jour: NaiveDate,
    ) -> Result<Option<LotVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsProposer)
            .await?;
        self.proposer_lot(etab, categorie_code, jour, Some((acteur, role)))
            .await
    }

    async fn proposer_lot(
        &self,
        etab: Uuid,
        categorie_code: &str,
        jour: NaiveDate,
        par: Option<(Uuid, &str)>,
    ) -> Result<Option<LotVue>, EntDbError> {
        if categorie(categorie_code).is_none() {
            return Err(invalide("catégorie inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // R-RG1 : règle validée, sinon rien.
        let regle = sqlx::query(
            "SELECT version, sort_final, visa_exige FROM cons_regle
              WHERE etablissement_id = $1 AND categorie_code = $2 AND etat = 'validee'",
        )
        .bind(etab)
        .bind(categorie_code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::ConflitDossier(
            "aucune règle validée pour cette catégorie : aucun sort final n'est possible",
        ))?;
        let version: i32 = regle.try_get("version").map_err(db)?;
        let sort: String = regle.try_get("sort_final").map_err(db)?;
        let visa: bool = regle.try_get("visa_exige").map_err(db)?;
        if !matches!(
            sort.as_str(),
            "destruction" | "tri" | "conservation_definitive"
        ) {
            return Err(EntDbError::ConflitDossier(
                "le sort final de cette catégorie ne passe pas par un lot (il suit un autre objet ou un autre socle)",
            ));
        }
        let ouvert: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM cons_lot WHERE etablissement_id = $1 AND categorie_code = $2
                AND etat NOT IN ('execute', 'annule')",
        )
        .bind(etab)
        .bind(categorie_code)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouvert > 0 {
            return Err(EntDbError::ConflitDossier(
                "un lot est déjà ouvert pour cette catégorie",
            ));
        }
        let candidats = sqlx::query(
            "SELECT objet_type, objet_id FROM cons_echeance
              WHERE etablissement_id = $1 AND categorie_code = $2 AND etat = 'intermediaire'
                AND sort_le IS NOT NULL AND sort_le <= $3
              ORDER BY sort_le, objet_id LIMIT $4 FOR UPDATE",
        )
        .bind(etab)
        .bind(categorie_code)
        .bind(jour)
        .bind(OBJETS_PAR_LOT_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Exclusions (§8.3.4) : gels (27 et discipline) et demandes de droit ouvertes (R-RG19).
        let mut retenus: Vec<(String, Uuid)> = Vec::new();
        for r in &candidats {
            let ot: String = r.try_get("objet_type").map_err(db)?;
            let oi: Uuid = r.try_get("objet_id").map_err(db)?;
            if blocage_sort_final(&mut tx, etab, &ot, oi).await?.is_none() {
                retenus.push((ot, oi));
            }
        }
        if retenus.is_empty() {
            tx.commit().await?;
            return Ok(None);
        }
        // Deux personnes pour détruire, ou trier puis effacer (R-RG7). Réglable, sauf pour les dossiers d'élèves.
        let double = matches!(sort.as_str(), "destruction" | "tri")
            && (retenus.iter().any(|(t, _)| t == "eleve")
                || crate::acces_controle::lire_reglage_acces(&mut tx, etab)
                    .await?
                    .suppression_deux_personnes
                    == 1);
        let id = Uuid::new_v4();
        let graine =
            i64::from_le_bytes(Uuid::new_v4().as_bytes()[..8].try_into().expect("8 octets")) >> 1;
        sqlx::query(
            "INSERT INTO cons_lot (id, etablissement_id, categorie_code, regle_version, sort_final, visa_exige,
                                   validations_requises, graine_echantillon, propose_par_compte_id, jour_de_reference)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(categorie_code)
        .bind(version)
        .bind(&sort)
        .bind(visa)
        .bind(if double { 2_i16 } else { 1_i16 })
        .bind(graine)
        .bind(par.map(|p| p.0))
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (ot, oi) in &retenus {
            sqlx::query(
                "INSERT INTO cons_lot_objet (id, etablissement_id, lot_id, objet_type, objet_id)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(ot)
            .bind(oi)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE cons_echeance SET etat = 'dans_lot', modifie_le = now()
                  WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4",
            )
            .bind(etab)
            .bind(categorie_code)
            .bind(ot)
            .bind(oi)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(&mut tx, etab, id, "propose", par).await?;
        let v = lire_lot(&mut tx, etab, id, false).await?;
        tx.commit().await?;
        Ok(Some(v))
    }

    /// RGP-270 — simule un lot : combien d'objets entreraient dans un lot proposé aujourd'hui, sans rien écrire.
    pub async fn conservation_simuler_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        categorie_code: &str,
        jour: NaiveDate,
    ) -> Result<i64, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsProposer)
            .await?;
        if categorie(categorie_code).is_none() {
            return Err(invalide("catégorie inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n: i64 = sqlx::query_scalar(
            &format!(
                "SELECT count(*) FROM cons_echeance e
                  WHERE e.etablissement_id = $1 AND e.categorie_code = $2 AND e.etat = 'intermediaire'
                    AND e.sort_le IS NOT NULL AND e.sort_le <= $3 AND {}",
                crate::conservation_socles::SANS_BLOCAGE
            ),
        )
        .bind(etab)
        .bind(categorie_code)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(n)
    }

    /// Lots de l'établissement, du plus récent au plus ancien (droit `conformite.lire`).
    pub async fn conservation_lots(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LotVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(&format!(
            "SELECT {COL_LOT} FROM cons_lot l WHERE l.etablissement_id = $1 ORDER BY l.propose_le DESC, l.id LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        rows.iter().map(lot_de).collect()
    }

    /// RGP-262 — ouvre l'échantillon d'un lot (droit `conservation.lots.valider`). Tracé avant d'être servi
    /// (R-RG8) ; fait passer le lot en relecture. Reproductible : même graine, même échantillon.
    pub async fn conservation_ouvrir_echantillon(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<Vec<ObjetEchantillon>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsValider)
            .await?;
        self.tracer_acces_sensible(
            etab,
            acteur,
            role,
            None,
            "conservation",
            "echantillon_lot",
            "Ouverture de l'échantillon d'un lot d'élimination",
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = lire_lot(&mut tx, etab, lot, true).await?;
        if !matches!(l.etat.as_str(), "propose" | "en_relecture") {
            return Err(EntDbError::ConflitDossier("ce lot n'est plus en relecture"));
        }
        let taille = ((l.objets + 9) / 10).clamp(5, 30);
        let graine: i64 = sqlx::query_scalar(
            "SELECT graine_echantillon FROM cons_lot WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let rows = sqlx::query(
            "SELECT objet_type, objet_id FROM cons_lot_objet
              WHERE etablissement_id = $1 AND lot_id = $2 AND retire_le IS NULL
              ORDER BY md5(objet_id::text || $3::text), objet_id LIMIT $4",
        )
        .bind(etab)
        .bind(lot)
        .bind(graine)
        .bind(taille)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if l.etat == "propose" {
            sqlx::query("UPDATE cons_lot SET etat = 'en_relecture', modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(lot)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser(
            &mut tx,
            etab,
            lot,
            "echantillon_ouvert",
            Some((acteur, role)),
        )
        .await?;
        tx.commit().await?;
        rows.iter()
            .map(|r| {
                Ok(ObjetEchantillon {
                    objet_type: r.try_get("objet_type").map_err(db)?,
                    objet_id: r.try_get("objet_id").map_err(db)?,
                })
            })
            .collect()
    }

    /// RGP-263 — retire un objet d'un lot, avec motif. Avant toute validation seulement : une validation porte
    /// sur le contenu du lot tel qu'elle l'a vu. L'objet retourne en conservation intermédiaire.
    pub async fn conservation_retirer_du_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
        objet_type: &str,
        objet_id: Uuid,
        motif: &str,
    ) -> Result<LotVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsProposer)
            .await?;
        if !motif_ok(motif) {
            return Err(invalide("motif : entre 3 et 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = lire_lot(&mut tx, etab, lot, true).await?;
        if !matches!(l.etat.as_str(), "propose" | "en_relecture") || l.validations_faites > 0 {
            return Err(EntDbError::ConflitDossier(
                "le contenu d'un lot ne change plus une fois qu'une validation est posée",
            ));
        }
        let n = sqlx::query(
            "UPDATE cons_lot_objet SET retire_motif = $5, retire_par_compte_id = $6, retire_le = now()
              WHERE etablissement_id = $1 AND lot_id = $2 AND objet_type = $3 AND objet_id = $4 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(lot)
        .bind(objet_type)
        .bind(objet_id)
        .bind(motif.trim())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        sqlx::query(
            "UPDATE cons_echeance SET etat = 'intermediaire', modifie_le = now()
              WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
                AND etat = 'dans_lot'",
        )
        .bind(etab)
        .bind(&l.categorie)
        .bind(objet_type)
        .bind(objet_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, lot, "objet_retire", Some((acteur, role))).await?;
        let v = lire_lot(&mut tx, etab, lot, false).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// RGP-264 — valide un lot (droit `conservation.lots.valider`), après ouverture de l'échantillon. Une même
    /// **personne** ne valide qu'une fois, quel que soit le nombre de ses comptes (R-RG7).
    pub async fn conservation_valider_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<LotVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = lire_lot(&mut tx, etab, lot, true).await?;
        if l.etat != "en_relecture" {
            return Err(EntDbError::ConflitDossier(
                "le lot se valide en relecture, après ouverture de l'échantillon",
            ));
        }
        if l.objets == 0 {
            return Err(EntDbError::ConflitDossier("un lot vide ne se valide pas"));
        }
        // Un tri des dossiers d'élèves se note avant validation (« aucun » est un choix explicite) : sinon tout serait
        // anonymisé sans qu'on ait rien mis de côté pour les archives.
        if l.sort_final == "tri" && l.categorie == "scol.dossier" {
            let tri_fait: bool = sqlx::query_scalar(
                "SELECT critere_tri IS NOT NULL FROM cons_lot WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(lot)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !tri_fait {
                return Err(EntDbError::ConflitDossier(
                    "choisissez d'abord les dossiers à verser aux archives (ou « aucun »)",
                ));
            }
        }
        let personne: Uuid = sqlx::query_scalar(
            "SELECT p.id FROM ent_personne p
              WHERE p.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Forbidden)?;
        let r = sqlx::query(
            "INSERT INTO cons_lot_validation (id, etablissement_id, lot_id, par_compte_id, par_personne_id)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lot)
        .bind(acteur)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier(
                "cette personne a déjà validé ce lot : une seconde personne est exigée",
            ));
        }
        journaliser(&mut tx, etab, lot, "valide", Some((acteur, role))).await?;
        let faites = l.validations_faites + 1;
        if faites >= i64::from(l.validations_requises) {
            let suivant = if l.visa_exige { "a_viser" } else { "valide" };
            sqlx::query("UPDATE cons_lot SET etat = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(lot)
                .bind(suivant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let v = lire_lot(&mut tx, etab, lot, false).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// RGP-266 — saisit le visa d'un lot validé (droit `conservation.visa.saisir`).
    pub async fn conservation_saisir_visa(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
        reference: &str,
        date_visa: NaiveDate,
        service: &str,
        piece_document_id: Option<Uuid>,
    ) -> Result<LotVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationVisaSaisir)
            .await?;
        if !(2..=120).contains(&reference.trim().chars().count())
            || !(2..=200).contains(&service.trim().chars().count())
        {
            return Err(invalide(
                "référence (2 à 120) et service (2 à 200 caractères) exigés",
            ));
        }
        if piece_document_id.is_none() {
            return Err(invalide("la pièce du visa est exigée (R-RG6)"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        if date_visa > jour {
            return Err(invalide("la date du visa ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = lire_lot(&mut tx, etab, lot, true).await?;
        if l.etat != "a_viser" {
            return Err(EntDbError::ConflitDossier(
                "seul un lot validé et soumis à visa reçoit un visa",
            ));
        }
        sqlx::query(
            "INSERT INTO cons_visa (id, etablissement_id, lot_id, reference, date_visa, service, piece_document_id,
                                    saisi_par_compte_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lot)
        .bind(reference.trim())
        .bind(date_visa)
        .bind(service.trim())
        .bind(piece_document_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE cons_lot SET etat = 'vise', modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lot)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(&mut tx, etab, lot, "visa_saisi", Some((acteur, role))).await?;
        let v = lire_lot(&mut tx, etab, lot, false).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// RGP-269 — annule un lot non exécuté (droit `conservation.lots.proposer`, motif exigé) : ses objets
    /// retournent en conservation intermédiaire.
    pub async fn conservation_annuler_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
        motif: &str,
    ) -> Result<LotVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsProposer)
            .await?;
        if !motif_ok(motif) {
            return Err(invalide("motif : entre 3 et 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = lire_lot(&mut tx, etab, lot, true).await?;
        if matches!(l.etat.as_str(), "en_execution" | "execute" | "annule") {
            return Err(EntDbError::ConflitDossier(
                "ce lot est en exécution, exécuté ou déjà annulé",
            ));
        }
        sqlx::query(
            "UPDATE cons_lot SET etat = 'annule', annule_le = now(), annule_par_compte_id = $3, annule_motif = $4,
                    modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot)
        .bind(acteur)
        .bind(motif.trim())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE cons_echeance e SET etat = 'intermediaire', modifie_le = now()
              FROM cons_lot_objet o
             WHERE o.etablissement_id = $1 AND o.lot_id = $2 AND o.retire_le IS NULL
               AND e.etablissement_id = o.etablissement_id AND e.categorie_code = $3
               AND e.objet_type = o.objet_type AND e.objet_id = o.objet_id AND e.etat = 'dans_lot'",
        )
        .bind(etab)
        .bind(lot)
        .bind(&l.categorie)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, lot, "annule", Some((acteur, role))).await?;
        let v = lire_lot(&mut tx, etab, lot, false).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// Garde de l'exécution (G8) : le lot est-il validé par le nombre de personnes requis et, si la règle
    /// l'exige, visé (R-RG6, R-RG7) ? Appel système.
    pub async fn conservation_lot_executable(
        &self,
        etab: Uuid,
        lot: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = lire_lot(&mut tx, etab, lot, false).await?;
        tx.commit().await?;
        Ok(l.validations_faites >= i64::from(l.validations_requises)
            && matches!(l.etat.as_str(), "valide" | "vise")
            && l.objets > 0)
    }

    /// RGP-265 (données) — le bordereau d'élimination, sans nom ni contenu (droit `conformite.lire`).
    pub async fn conservation_bordereau(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<BordereauDonnees, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = lire_lot(&mut tx, etab, lot, false).await?;
        let r = sqlx::query(
            "SELECT min(e.fait_generateur_le) AS premier, max(e.fait_generateur_le) AS dernier
               FROM cons_lot_objet o
               JOIN cons_echeance e ON e.etablissement_id = o.etablissement_id AND e.categorie_code = $3
                                   AND e.objet_type = o.objet_type AND e.objet_id = o.objet_id
              WHERE o.etablissement_id = $1 AND o.lot_id = $2 AND o.retire_le IS NULL",
        )
        .bind(etab)
        .bind(lot)
        .bind(&l.categorie)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let c = categorie(&l.categorie).ok_or(invalide("catégorie inconnue"))?;
        Ok(BordereauDonnees {
            lot_id: l.id,
            categorie: l.categorie,
            libelle: c.libelle.to_string(),
            source: c.source.to_string(),
            regle_version: l.regle_version,
            sort_final: l.sort_final,
            objets: l.objets,
            premier_fait_le: r.try_get("premier").map_err(db)?,
            dernier_fait_le: r.try_get("dernier").map_err(db)?,
        })
    }
}
