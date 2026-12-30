//! Socle 49 (paie), lot RH2c (`docs/socles/49_PAIE.md` §9 ; RHP-111 à 116, 121, 128, 129, 131 ; RR-09, CRH-08) : compléments du
//! contrat.
//!
//! * **recrutement minimal** : postes à pourvoir, candidats (identité et contact seulement), décision, **purge à `purger_le`**
//!   (deux ans au plus, un an par défaut) ; droit `rh.recruter` ;
//! * **DPAE attestée** : l'accusé est saisi, jamais déposé par ScolIA ; une par contrat signé, en ajout seul ; `tardive` si elle
//!   est postérieure au début du contrat ; liste des contrats signés sans DPAE (tâche bloquante) ; droit `rh.dossier.gerer` ;
//! * **titres de séjour** : type, validité et échéance, **jamais le numéro** ; paliers J-90 et J-30 ;
//! * **requalification (CRH-08)** : alerte sur une chaîne de CDD ; **seuils [NV]** (3 CDD successifs à 31 jours d'écart au plus,
//!   18 mois cumulés), à valider avec le juriste (Q-RH5) ; le lot ne lève pas le [NV] ;
//! * **registre unique du personnel** (RR-09) **dérivé** des contrats, jamais saisi deux fois ; conservé 5 ans après la sortie ;
//!   droit `rh.registre.lire`, lecture journalisée ;
//! * **lien d'embauche** nominatif à usage unique : jeton `etablissement.secret`, seule l'empreinte SHA-256 est conservée, rejeu
//!   refusé, expiration ; l'ouverture est journalisée au nom de l'émetteur (le candidat n'a pas de compte).
//!
//! Hors de ce lot : génération des documents (contrat, avenant) et signature électronique du socle 7, dépôt des pièces par le lien
//! (RH1B les porte), avis écrit au candidat, mentions du registre absentes du dossier (nationalité, naissance, emploi).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, Months, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const TYPES_POSTE: [&str; 5] = ["cdi", "cdd", "alternance", "vacation", "autre"];
const TYPES_TITRE: [&str; 6] = [
    "carte_sejour",
    "carte_resident",
    "recepisse",
    "autorisation_travail",
    "visa_long_sejour",
    "autre",
];
/// [NV] Nombre de CDD successifs à partir duquel on alerte (juriste, Q-RH5).
pub const SEUIL_CHAINE_CDD: usize = 3;
/// [NV] Écart maximal, en jours, entre deux CDD pour les dire successifs.
pub const ECART_CHAINE_JOURS: i64 = 31;
/// [NV] Durée cumulée maximale d'une chaîne de CDD, en jours (18 mois).
pub const SEUIL_DUREE_JOURS: i64 = 548;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn texte_valide(s: &str, max: usize) -> bool {
    let t = s.trim();
    !t.is_empty() && t.chars().count() <= max && !t.chars().any(char::is_control)
}

/// Résultat de l'analyse d'une chaîne de CDD : (nombre de contrats, jours cumulés) de la plus longue chaîne.
/// Les contrats sont des intervalles `[du, fin]` ; une chaîne continue tant que l'écart au précédent est de
/// `ECART_CHAINE_JOURS` jours au plus.
pub fn plus_longue_chaine(mut cdd: Vec<(NaiveDate, NaiveDate)>) -> (usize, i64) {
    cdd.sort();
    let mut meilleur = (0usize, 0i64);
    let mut courant: Option<(usize, i64, NaiveDate)> = None;
    for (du, fin) in cdd {
        let jours = (fin - du).num_days() + 1;
        courant = match courant {
            Some((n, cumul, fin_prec)) if (du - fin_prec).num_days() <= ECART_CHAINE_JOURS => {
                Some((n + 1, cumul + jours, fin.max(fin_prec)))
            }
            _ => Some((1, jours, fin)),
        };
        if let Some((n, cumul, _)) = courant {
            if (n, cumul) > meilleur {
                meilleur = (n, cumul);
            }
        }
    }
    meilleur
}

/// Alerte de requalification d'une chaîne, si un seuil [NV] est atteint.
pub fn alerte_requalification(
    cdd: Vec<(NaiveDate, NaiveDate)>,
) -> Option<(&'static str, usize, i64)> {
    let (n, jours) = plus_longue_chaine(cdd);
    if n >= SEUIL_CHAINE_CDD {
        Some(("chaine_cdd", n, jours))
    } else if n >= 2 && jours > SEUIL_DUREE_JOURS {
        Some(("duree_cumulee", n, jours))
    } else {
        None
    }
}

fn hacher(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl PgEnt {
    // ───────────────────────── Recrutement minimal ─────────────────────────

    /// Ouvre un poste à pourvoir (`rh.recruter`).
    pub async fn rh_ouvrir_poste_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &OuvrirPosteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PosteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRecruter)
            .await?;
        let intitule = s.intitule.trim();
        if intitule.chars().count() < 3 || !texte_valide(intitule, 120) {
            return Err(refus("intitulé de 3 à 120 caractères"));
        }
        if !TYPES_POSTE.contains(&s.type_contrat.as_str()) {
            return Err(refus("type de contrat inconnu"));
        }
        if !(1..=10_000).contains(&s.quotite_bps) {
            return Err(refus("quotité de 1 à 10 000 points de base"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_poste (id, etablissement_id, intitule, type_contrat, quotite_bps, ouvert_le, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(intitule)
        .bind(&s.type_contrat)
        .bind(s.quotite_bps)
        .bind(s.ouvert_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "poste_ouvert",
            None,
            Some(id),
            Some(&s.type_contrat),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PosteDto {
            id,
            intitule: intitule.to_string(),
            type_contrat: s.type_contrat.clone(),
            quotite_bps: s.quotite_bps,
            ouvert_le: s.ouvert_le,
            ferme_le: None,
        })
    }

    /// Ferme un poste (`rh.recruter`) ; plus de candidature possible.
    pub async fn rh_fermer_poste_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        poste: Uuid,
        le: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRecruter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rh_poste SET ferme_le = $3 WHERE etablissement_id = $1 AND id = $2 AND ferme_le IS NULL AND ouvert_le <= $3",
        )
        .bind(etab)
        .bind(poste)
        .bind(le)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "poste introuvable, déjà fermé ou fermé avant son ouverture",
            ));
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "poste_ferme",
            None,
            Some(poste),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Postes de l'établissement (`rh.recruter`).
    pub async fn rh_postes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PosteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRecruter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, i32, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, intitule, type_contrat, quotite_bps, ouvert_le, ferme_le FROM ent_rh_poste WHERE etablissement_id = $1 ORDER BY ouvert_le DESC, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, intitule, type_contrat, quotite_bps, ouvert_le, ferme_le)| PosteDto {
                    id,
                    intitule,
                    type_contrat,
                    quotite_bps,
                    ouvert_le,
                    ferme_le,
                },
            )
            .collect())
    }

    /// Enregistre un candidat (`rh.recruter`) : identité et contact seulement, purge programmée.
    pub async fn rh_enregistrer_candidat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        poste: Uuid,
        s: &EnregistrerCandidatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CandidatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRecruter)
            .await?;
        let (nom, prenom) = (s.nom.trim(), s.prenom.trim());
        if !texte_valide(nom, 100) || !texte_valide(prenom, 100) {
            return Err(refus("nom et prénom de 1 à 100 caractères"));
        }
        let contact = s
            .contact
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if contact.is_some_and(|c| c.chars().count() < 3 || !texte_valide(c, 160)) {
            return Err(refus("contact de 3 à 160 caractères"));
        }
        let purger = s
            .purger_le
            .unwrap_or_else(|| s.recu_le + Duration::days(365));
        if purger <= s.recu_le || purger > s.recu_le + Duration::days(731) {
            return Err(refus(
                "la purge a lieu après la réception, deux ans au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ferme: Option<Option<NaiveDate>> = sqlx::query_scalar(
            "SELECT ferme_le FROM ent_rh_poste WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(poste)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match ferme {
            None => return Err(introuvable()),
            Some(Some(_)) => return Err(conflit("ce poste est fermé")),
            Some(None) => {}
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_candidat (id, etablissement_id, poste_id, nom, prenom, contact, recu_le, purger_le, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(poste)
        .bind(nom)
        .bind(prenom)
        .bind(contact)
        .bind(s.recu_le)
        .bind(purger)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "candidat_recu",
            None,
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(CandidatDto {
            id,
            poste_id: poste,
            nom: nom.to_string(),
            prenom: prenom.to_string(),
            contact: contact.map(str::to_string),
            statut: "recu".into(),
            recu_le: s.recu_le,
            purger_le: purger,
        })
    }

    /// Décide d'une candidature (`rh.recruter`) : retenu ou non retenu, une seule fois.
    pub async fn rh_decider_candidat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        candidat: Uuid,
        s: &DeciderCandidatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRecruter)
            .await?;
        let statut = if s.retenu { "retenu" } else { "non_retenu" };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rh_candidat SET statut = $3, decide_par_user_id = $4, decide_le = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'recu'",
        )
        .bind(etab)
        .bind(candidat)
        .bind(statut)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("candidature introuvable ou déjà décidée"));
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "candidat_decide",
            None,
            Some(candidat),
            Some(statut),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Candidats d'un poste (`rh.recruter`).
    pub async fn rh_candidats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        poste: Uuid,
    ) -> Result<Vec<CandidatDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRecruter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(
            Uuid,
            String,
            String,
            Option<String>,
            String,
            NaiveDate,
            NaiveDate,
        )> = sqlx::query_as(
            "SELECT id, nom, prenom, contact, statut, recu_le, purger_le FROM ent_rh_candidat \
              WHERE etablissement_id = $1 AND poste_id = $2 ORDER BY recu_le, id",
        )
        .bind(etab)
        .bind(poste)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, nom, prenom, contact, statut, recu_le, purger_le)| CandidatDto {
                    id,
                    poste_id: poste,
                    nom,
                    prenom,
                    contact,
                    statut,
                    recu_le,
                    purger_le,
                },
            )
            .collect())
    }

    /// Purge les candidatures dont la date de purge est atteinte (`rh.recruter`, S-4915) ; rend leur nombre.
    pub async fn rh_purger_candidats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<i64, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRecruter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_rh_candidat WHERE etablissement_id = $1 AND purger_le <= $2",
        )
        .bind(etab)
        .bind(au)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected() as i64;
        if n > 0 {
            journaliser_detail(
                &mut tx,
                etab,
                actor,
                "candidats_purges",
                None,
                None,
                None,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    // ───────────────────────── DPAE ─────────────────────────

    /// Atteste la DPAE d'un contrat signé (`rh.dossier.gerer`) : une seule fois, en ajout seul.
    pub async fn rh_attester_dpae_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        s: &AttesterDpaeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DpaeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let r = s.accuse_ref.trim();
        let ok = r.len() >= 3
            && r.len() <= 40
            && r.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
            && r.chars()
                .all(|c| c.is_ascii_alphanumeric() || " ._/-".contains(c));
        if !ok {
            return Err(refus(
                "référence d'accusé de 3 à 40 caractères (lettres, chiffres, espace . _ / -)",
            ));
        }
        if s.deposee_le > domain_eleve::horloge::date_paris(maintenant) {
            return Err(refus("la DPAE ne peut pas être déposée dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, du): (Uuid, NaiveDate) = sqlx::query_as(
            "SELECT salarie_id, du FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 AND etat IN ('signe', 'en_cours', 'rompu', 'termine')",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("la DPAE s'atteste sur un contrat signé"))?;
        sqlx::query(
            "INSERT INTO ent_rh_dpae (id, etablissement_id, contrat_id, deposee_le, accuse_ref, saisi_par_user_id, saisi_le) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(contrat)
        .bind(s.deposee_le)
        .bind(r)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => conflit("la DPAE de ce contrat est déjà attestée"),
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "dpae_attestee",
            Some(salarie),
            Some(contrat),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DpaeDto {
            contrat_id: contrat,
            deposee_le: s.deposee_le,
            accuse_ref: r.to_string(),
            tardive: s.deposee_le > du,
        })
    }

    /// Contrats signés qui commencent au plus tard `au` sans DPAE attestée (`rh.dossier.gerer` ou `rh.dossier.lire`).
    pub async fn rh_dpae_manquantes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
    ) -> Result<Vec<DpaeManquanteDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT c.id, c.salarie_id, c.du FROM ent_rh_contrat c \
              WHERE c.etablissement_id = $1 AND c.etat IN ('signe', 'en_cours') AND c.du <= $2 \
                AND NOT EXISTS (SELECT 1 FROM ent_rh_dpae d WHERE d.etablissement_id = c.etablissement_id AND d.contrat_id = c.id) \
              ORDER BY c.du, c.id",
        )
        .bind(etab)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(contrat_id, salarie_id, du)| DpaeManquanteDto {
                contrat_id,
                salarie_id,
                du,
            })
            .collect())
    }

    // ───────────────────────── Titres de séjour ─────────────────────────

    /// Enregistre un titre de séjour (`rh.dossier.gerer`) : type, validité, échéance ; jamais le numéro.
    pub async fn rh_saisir_titre_sejour_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &SaisirTitreSejourBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        if !TYPES_TITRE.contains(&s.type_titre.as_str()) {
            return Err(refus("type de titre inconnu"));
        }
        if s.expire_le <= s.valable_du {
            return Err(refus("l'échéance suit le début de validité"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_titre_sejour (id, etablissement_id, salarie_id, type_titre, valable_du, expire_le, saisi_par_user_id, saisi_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(&s.type_titre)
        .bind(s.valable_du)
        .bind(s.expire_le)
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
            "titre_sejour_saisi",
            Some(salarie),
            Some(id),
            Some(&s.type_titre),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Titres de séjour (le plus récent de chaque salarié) échus ou à moins de 90 jours de l'échéance (`rh.dossier.gerer` ou
    /// `rh.dossier.lire`) : paliers `j90`, `j30`, `echu`.
    pub async fn rh_titres_sejour_a_echeance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
    ) -> Result<Vec<TitreSejourDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT DISTINCT ON (salarie_id) id, salarie_id, type_titre, valable_du, expire_le FROM ent_rh_titre_sejour \
              WHERE etablissement_id = $1 ORDER BY salarie_id, expire_le DESC, saisi_le DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut r: Vec<TitreSejourDto> = l
            .into_iter()
            .filter_map(|(id, salarie_id, type_titre, valable_du, expire_le)| {
                let jours = (expire_le - au).num_days();
                let palier = match jours {
                    j if j < 0 => "echu",
                    0..=30 => "j30",
                    31..=90 => "j90",
                    _ => return None,
                };
                Some(TitreSejourDto {
                    id,
                    salarie_id,
                    type_titre,
                    valable_du,
                    expire_le,
                    jours_restants: jours,
                    palier: palier.into(),
                })
            })
            .collect();
        r.sort_by_key(|t| (t.expire_le, t.salarie_id));
        Ok(r)
    }

    // ───────────────────────── Requalification et registre ─────────────────────────

    /// Alertes de requalification d'une chaîne de CDD (CRH-08) ; seuils [NV]. `rh.dossier.gerer` ou `rh.dossier.lire`.
    pub async fn rh_alertes_requalification_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
    ) -> Result<Vec<AlerteRequalificationDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT salarie_id, du, COALESCE(fin_le, au, $2::date) FROM ent_rh_contrat \
              WHERE etablissement_id = $1 AND type_contrat = 'cdd' AND etat IN ('signe', 'en_cours', 'rompu', 'termine') \
              ORDER BY salarie_id, du",
        )
        .bind(etab)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut par_salarie: Vec<(Uuid, Vec<(NaiveDate, NaiveDate)>)> = Vec::new();
        for (s, du, fin) in l {
            match par_salarie.last_mut() {
                Some((id, v)) if *id == s => v.push((du, fin.max(du))),
                _ => par_salarie.push((s, vec![(du, fin.max(du))])),
            }
        }
        Ok(par_salarie
            .into_iter()
            .filter_map(|(salarie_id, v)| {
                alerte_requalification(v).map(|(code, n, jours)| AlerteRequalificationDto {
                    salarie_id,
                    code: code.into(),
                    nombre_contrats: n as i32,
                    jours_cumules: jours,
                })
            })
            .collect())
    }

    /// Registre unique du personnel (RR-09, RHP-131) **dérivé des contrats** signés : entrées et sorties, conservé cinq ans après
    /// la sortie. `rh.registre.lire`, lecture journalisée.
    pub async fn rh_registre_unique_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RegistreLigneDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRegistreLire)
            .await?;
        let limite = au
            .checked_sub_months(Months::new(60))
            .unwrap_or(NaiveDate::MIN);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, Option<String>, String, NaiveDate, Option<NaiveDate>, String)> = sqlx::query_as(
            "SELECT c.id, c.salarie_id, s.matricule, p.nom, p.prenom, c.type_contrat, c.du, COALESCE(c.fin_le, c.au), c.etat \
               FROM ent_rh_contrat c \
               JOIN ent_rh_salarie s ON s.etablissement_id = c.etablissement_id AND s.id = c.salarie_id \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE c.etablissement_id = $1 AND c.etat IN ('signe', 'en_cours', 'rompu', 'termine') \
                AND (COALESCE(c.fin_le, c.au) IS NULL OR COALESCE(c.fin_le, c.au) >= $2) \
              ORDER BY c.du, c.id",
        )
        .bind(etab)
        .bind(limite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "registre_lu",
            None,
            None,
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    contrat_id,
                    salarie_id,
                    matricule,
                    nom,
                    prenom,
                    type_contrat,
                    entree_le,
                    sortie_le,
                    etat,
                )| RegistreLigneDto {
                    contrat_id,
                    salarie_id,
                    matricule,
                    nom,
                    prenom,
                    type_contrat,
                    entree_le,
                    sortie_le,
                    etat,
                },
            )
            .collect())
    }

    // ───────────────────────── Lien d'embauche ─────────────────────────

    /// Crée un lien de dossier d'embauche nominatif à usage unique (`rh.dossier.gerer`), valable `jours` jours (1 à 30). Le jeton
    /// n'est rendu qu'ici ; seule son empreinte est conservée.
    pub async fn rh_creer_lien_embauche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        jours: i64,
        maintenant: DateTime<Utc>,
    ) -> Result<LienEmbaucheDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        if !(1..=30).contains(&jours) {
            return Err(refus("validité du lien de 1 à 30 jours"));
        }
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let jeton = format!("{}.{}", etab.simple(), secret);
        let expire = maintenant + Duration::days(jours);
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Un nouveau lien éteint les précédents : un lien envoyé à la mauvaise adresse ne reste pas utilisable.
        sqlx::query(
            "UPDATE ent_rh_embauche_lien SET utilise_le = $3 WHERE etablissement_id = $1 AND salarie_id = $2 AND utilise_le IS NULL",
        )
        .bind(etab)
        .bind(salarie)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_embauche_lien (id, etablissement_id, salarie_id, jeton_hash, expire_le, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(hacher(&secret))
        .bind(expire)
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
            "lien_embauche_cree",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(LienEmbaucheDto {
            id,
            salarie_id: salarie,
            jeton,
            expire_le: expire,
        })
    }

    /// Consomme un lien d'embauche (usage unique) et rend le salarié concerné. Tout échec (jeton mal formé, inconnu, expiré, déjà
    /// utilisé) rend le même refus : aucun indice sur l'existence du lien.
    pub async fn rh_utiliser_lien_embauche_a(
        &self,
        jeton: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(Uuid, Uuid), EntDbError> {
        let invalide = || refus("lien invalide, expiré ou déjà utilisé");
        let (e, secret) = jeton.split_once('.').ok_or_else(invalide)?;
        let etab = Uuid::parse_str(e).map_err(|_| invalide())?;
        if secret.len() != 64 || !secret.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_rh_embauche_lien SET utilise_le = $3 \
              WHERE etablissement_id = $1 AND jeton_hash = $2 AND utilise_le IS NULL AND expire_le > $3 \
          RETURNING id, salarie_id, cree_par_user_id",
        )
        .bind(etab)
        .bind(hacher(secret))
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (id, salarie, emetteur) = r.ok_or_else(invalide)?;
        // Le candidat n'a pas de compte : l'ouverture est journalisée au nom de l'émetteur du lien.
        journaliser_detail(
            &mut tx,
            etab,
            emetteur,
            "lien_embauche_utilise",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok((etab, salarie))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    #[test]
    fn chaine_de_cdd() {
        // Trois CDD successifs : alerte (seuil [NV]).
        let v = vec![
            (d(1, 1), d(1, 31)),
            (d(2, 1), d(2, 28)),
            (d(3, 5), d(3, 31)),
        ];
        assert_eq!(alerte_requalification(v).map(|a| a.0), Some("chaine_cdd"));
        // Deux CDD distants de plus de 31 jours : pas une chaîne.
        let v = vec![(d(1, 1), d(1, 31)), (d(4, 1), d(4, 30))];
        assert_eq!(alerte_requalification(v), None);
        // Deux CDD qui cumulent plus de 18 mois : alerte de durée.
        let long = vec![
            (
                NaiveDate::from_ymd_opt(2024, 9, 1).unwrap(),
                NaiveDate::from_ymd_opt(2025, 6, 30).unwrap(),
            ),
            (
                NaiveDate::from_ymd_opt(2025, 7, 1).unwrap(),
                NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
            ),
        ];
        assert_eq!(
            alerte_requalification(long).map(|a| a.0),
            Some("duree_cumulee")
        );
        // Un seul CDD, même long : aucune alerte ici (la durée maximale d'un contrat relève de RH2a).
        assert_eq!(alerte_requalification(vec![(d(1, 1), d(12, 31))]), None);
        // La chaîne la plus longue gagne, quel que soit l'ordre d'entrée.
        let v = vec![
            (d(8, 1), d(8, 31)),
            (d(1, 1), d(1, 31)),
            (d(2, 1), d(2, 28)),
            (d(3, 1), d(3, 31)),
            (d(3, 1), d(3, 31)),
        ];
        assert_eq!(plus_longue_chaine(v).0, 4);
    }

    #[test]
    fn empreinte_du_jeton() {
        assert_eq!(hacher("a").len(), 64);
        assert_ne!(hacher("a"), hacher("b"));
    }
}
