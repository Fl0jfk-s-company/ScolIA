//! Paiements, lot P14 : établissement public (EPLE) (`25_PAIEMENTS.md` PAY-222, PAY-233 à PAY-235, R-P31, R-P33 ; décret
//! 2020-542, C. éducation R. 421-68 et R. 421-69 ; migration 5516).
//!
//! | Commande / lecture                    | Qui                          | Effet                                                                          |
//! |---------------------------------------|------------------------------|--------------------------------------------------------------------------------|
//! | `regie_nommer_for_actor`              | agent comptable (agrément)   | nomme le régisseur ; **jamais l'ordonnateur** ; plafond d'encaisse             |
//! | `regie_fin_for_actor`                 | agent comptable              | met fin à la nomination                                                        |
//! | `regie_verser_for_actor`              | le régisseur seul            | verse l'encaisse au comptable, sans dépasser l'encaisse                        |
//! | `regie_for_actor`                     | lecture                      | encaisse, plafond, versements                                                  |
//! | `transmission_proposer_for_actor`     | comptabilité                 | propose la transmission d'un impayé (état de créance du jour)                  |
//! | `transmission_decider_for_actor`      | **ordonnateur (direction)**  | autorise la poursuite par l'agent comptable, ou propose la non-valeur au CA    |
//! | `organisme_attendre_for_actor`        | comptabilité                 | somme attendue d'un organisme payeur et délai de mandatement                   |
//! | `organisme_recu_for_actor`            | comptabilité                 | pose la réception, une fois                                                    |
//!
//! Garanties : **établissement public seulement** (régime de l'entité de facturation, jamais deviné) ; l'ordonnateur (direction,
//! administrateur) n'est jamais régisseur, et l'agent comptable qui agrée n'est pas le régisseur (contrainte SQL aussi) ; aucune
//! transmission si une procédure de surendettement est en cours ; mise en demeure contentieuse et perte ne sont pas des gestes
//! de l'ordonnateur dans ScolIA ; rien ne se supprime. Le format d'export vers le comptable (Op@le) reste à confirmer [NV].

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paiements_public::*;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, introuvable, invalide, prochain_numero, verrou_foyer,
};
use crate::paiements_creancier::{evt, motif_valide, nom_foyer};
use crate::paiements_surendettement::etat_de_creance;
use crate::service::{EntDbError, PgEnt};
use crate::voyages_argent_repo::regime_public;

pub const EVT_REGIE: &str = "paiements.regie";
pub const EVT_TRANSMISSION: &str = "paiements.transmis_comptable";
const PLAFOND_ENCAISSE_MAX: i64 = 100_000_000;

/// Rôles de l'ordonnateur : jamais régisseur.
pub fn role_ordonnateur(role: &str) -> bool {
    matches!(role, "direction" | "admin")
}

/// Décision de l'ordonnateur : `autoriser` → `autorisee`, `non_valeur` → `non_valeur_proposee`.
pub fn statut_decision(decision: &str) -> Option<&'static str> {
    match decision {
        "autoriser" => Some("autorisee"),
        "non_valeur" => Some("non_valeur_proposee"),
        _ => None,
    }
}

/// R-P31 : une relance à l'organisme n'est possible qu'une fois le délai passé sans réception.
pub fn relance_organisme_possible(
    recu: Option<NaiveDate>,
    attendu: NaiveDate,
    jour: NaiveDate,
) -> bool {
    recu.is_none() && jour > attendu
}

async fn exiger_public(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    match regime_public(conn, etab).await? {
        Some(true) => Ok(()),
        Some(false) => Err(conflit("fonction réservée aux établissements publics")),
        None => Err(conflit(
            "régime de l'établissement non configuré (entité de facturation)",
        )),
    }
}

type LigneNomination = (Uuid, Uuid, Uuid, NaiveDate, i64, NaiveDate);

async fn nomination_active(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    verrou: bool,
) -> Result<Option<LigneNomination>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT id, regisseur_id, agrement_par, agrement_le, plafond_encaisse_centimes, debut FROM ent_pay_regie_nomination
          WHERE etablissement_id = $1 AND fin IS NULL{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

/// Espèces et chèques encaissés depuis le début de la nomination (règlements non annulés), moins les versements.
async fn encaisse(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    nomination: Uuid,
    debut: NaiveDate,
) -> Result<i64, EntDbError> {
    let (e,): (i64,) = sqlx::query_as(
        "SELECT (COALESCE((SELECT sum(r.montant_centimes) FROM ent_fin_reglement r
                    WHERE r.etablissement_id = $1 AND r.moyen IN ('especes', 'cheque') AND r.recu_le >= $3
                      AND NOT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a WHERE a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id)), 0)
               - COALESCE((SELECT sum(v.montant_centimes) FROM ent_pay_regie_versement v WHERE v.etablissement_id = $1 AND v.nomination_id = $2), 0))::bigint",
    )
    .bind(etab)
    .bind(nomination)
    .bind(debut)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(e)
}

impl PgEnt {
    /// PAY-233 : nommer le régisseur. L'acteur est l'agent comptable qui donne son agrément ; il n'est pas le régisseur.
    pub async fn regie_nommer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &NommerRegisseurBody,
    ) -> Result<NominationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        if !(1..=PLAFOND_ENCAISSE_MAX).contains(&b.plafond_encaisse_centimes) {
            return Err(invalide("plafond d'encaisse entre 0,01 € et 1 000 000 €"));
        }
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        if crate::individu::meme_individu(&mut tx, etab, b.regisseur_id, actor).await? {
            return Err(invalide(
                "l'agent comptable qui agrée ne peut pas être le régisseur",
            ));
        }
        let role_candidat: Option<String> =
            sqlx::query_scalar("SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'")
                .bind(etab)
                .bind(b.regisseur_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let role_candidat = role_candidat
            .ok_or_else(|| invalide("le régisseur n'est pas un personnel de l'établissement"))?;
        if role_ordonnateur(&role_candidat) {
            return Err(invalide(
                "l'ordonnateur n'est jamais régisseur (décret 2020-542)",
            ));
        }
        if !self
            .a_action_etablissement(
                etab,
                b.regisseur_id,
                &role_candidat,
                Action::PaiementsEncaisser,
            )
            .await?
        {
            return Err(invalide("le régisseur doit pouvoir encaisser au guichet"));
        }
        if nomination_active(&mut tx, etab, true).await?.is_some() {
            return Err(conflit(
                "une nomination est déjà en cours : y mettre fin d'abord",
            ));
        }
        let id = Uuid::new_v4();
        let jour = aujourd_hui();
        sqlx::query(
            "INSERT INTO ent_pay_regie_nomination (id, etablissement_id, regisseur_id, agrement_par, agrement_le, plafond_encaisse_centimes, debut)
             VALUES ($1, $2, $3, $4, $5, $6, $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.regisseur_id)
        .bind(actor)
        .bind(jour)
        .bind(b.plafond_encaisse_centimes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_REGIE}_nomme"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "regie.nommer",
                "regie",
            )
            .objet(id),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(NominationDto {
            id,
            regisseur_id: b.regisseur_id,
            agrement_par: actor,
            agrement_le: jour,
            plafond_encaisse_centimes: b.plafond_encaisse_centimes,
            debut: jour,
        })
    }

    /// Met fin à la nomination en cours ; l'encaisse doit être entièrement versée.
    pub async fn regie_fin_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let n = nomination_active(&mut tx, etab, true)
            .await?
            .ok_or_else(introuvable)?;
        if encaisse(&mut tx, etab, n.0, n.5).await? > 0 {
            return Err(conflit(
                "l'encaisse n'est pas entièrement versée au comptable",
            ));
        }
        sqlx::query(
            "UPDATE ent_pay_regie_nomination SET fin = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(n.0)
        .bind(aujourd_hui().max(n.5))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_REGIE}_terminee"),
            n.0,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "regie.fin",
                "regie",
            )
            .objet(n.0),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PAY-233 : versement de l'encaisse au comptable, par le régisseur seul (pas d'autre personne, pas la direction).
    pub async fn regie_verser_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &VerserRegieBody,
    ) -> Result<VersementRegieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaiementsEncaisser)
            .await?;
        let bordereau = b.bordereau.trim();
        if bordereau.is_empty() || bordereau.chars().count() > 60 {
            return Err(invalide("bordereau : de 1 à 60 caractères"));
        }
        if b.montant_centimes < 1 {
            return Err(invalide("montant à verser positif"));
        }
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let n = nomination_active(&mut tx, etab, true)
            .await?
            .ok_or_else(|| conflit("aucune régie en cours"))?;
        if n.1 != actor {
            return Err(EntDbError::Forbidden);
        }
        if b.montant_centimes > encaisse(&mut tx, etab, n.0, n.5).await? {
            return Err(conflit("le versement dépasse l'encaisse de la régie"));
        }
        let id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_regie_versement").await?;
        let jour = aujourd_hui();
        sqlx::query(
            "INSERT INTO ent_pay_regie_versement (id, etablissement_id, numero, nomination_id, montant_centimes, verse_le, bordereau, par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(n.0)
        .bind(b.montant_centimes)
        .bind(jour)
        .bind(bordereau)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_REGIE}_versement"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "regie.verser",
                "regie",
            )
            .objet(id)
            .montant(b.montant_centimes),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(VersementRegieDto {
            numero,
            montant_centimes: b.montant_centimes,
            verse_le: jour,
            bordereau: bordereau.to_string(),
        })
    }

    pub async fn regie_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<RegieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaiementsLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let n = nomination_active(&mut tx, etab, false).await?;
        let Some(n) = n else {
            tx.commit().await.map_err(db)?;
            return Ok(RegieDto {
                nomination: None,
                encaisse_centimes: 0,
                plafond_depasse: false,
                versements: Vec::new(),
            });
        };
        let enc = encaisse(&mut tx, etab, n.0, n.5).await?;
        let v: Vec<(i64, i64, NaiveDate, String)> = sqlx::query_as(
            "SELECT numero, montant_centimes, verse_le, bordereau FROM ent_pay_regie_versement
              WHERE etablissement_id = $1 AND nomination_id = $2 ORDER BY numero DESC LIMIT 100",
        )
        .bind(etab)
        .bind(n.0)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(RegieDto {
            nomination: Some(NominationDto {
                id: n.0,
                regisseur_id: n.1,
                agrement_par: n.2,
                agrement_le: n.3,
                plafond_encaisse_centimes: n.4,
                debut: n.5,
            }),
            encaisse_centimes: enc,
            plafond_depasse: enc > n.4,
            versements: v
                .into_iter()
                .map(|r| VersementRegieDto {
                    numero: r.0,
                    montant_centimes: r.1,
                    verse_le: r.2,
                    bordereau: r.3,
                })
                .collect(),
        })
    }

    /// PAY-235 : proposer de transmettre l'impayé d'un foyer à l'agent comptable.
    pub async fn transmission_proposer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ProposerTransmissionBody,
    ) -> Result<TransmissionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_foyer WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let (gele,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_pay_surendettement WHERE etablissement_id = $1 AND foyer_id = $2 AND statut IN ('ouvert', 'plan', 'mesures'))",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if gele {
            return Err(conflit(
                "procédure de surendettement en cours : aucune poursuite (R-P25)",
            ));
        }
        let (montant, pieces) = etat_de_creance(&mut tx, etab, b.foyer_id, aujourd_hui()).await?;
        if montant <= 0 {
            return Err(conflit("rien n'est dû par ce foyer"));
        }
        let (attente,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_pay_transmission_comptable WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'proposee')",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if attente {
            return Err(conflit(
                "une transmission est déjà en attente de décision pour ce foyer",
            ));
        }
        let id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_transmission").await?;
        sqlx::query(
            "INSERT INTO ent_pay_transmission_comptable (id, etablissement_id, numero, foyer_id, montant_centimes, nb_pieces, propose_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(b.foyer_id)
        .bind(montant)
        .bind(pieces)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_TRANSMISSION}_proposee"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "transmission.proposer",
                "transmission",
            )
            .objet(id)
            .foyer(b.foyer_id),
        )
        .await?;
        let t = Self::transmission_une(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(t)
    }

    /// R-P33 : l'ordonnateur (direction) autorise la poursuite, ou propose la non-valeur au conseil d'administration.
    pub async fn transmission_decider_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionTransmissionBody,
    ) -> Result<TransmissionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        if !role_ordonnateur(role) {
            return Err(EntDbError::Forbidden);
        }
        let statut = statut_decision(b.decision.trim())
            .ok_or_else(|| invalide("décision : autoriser ou non_valeur"))?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let t = Self::transmission_une(&mut tx, etab, id).await?;
        if t.statut != "proposee" {
            return Err(conflit("décision déjà prise"));
        }
        verrou_foyer(&mut tx, etab, t.foyer_id).await?;
        sqlx::query(
            "UPDATE ent_pay_transmission_comptable SET statut = $3, decision_par = $4, decision_le = now(), decision_motif = $5
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(statut)
        .bind(actor)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_TRANSMISSION}_decidee"),
            id,
            Some(actor),
            &[("statut", statut.to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "transmission.decider",
                "transmission",
            )
            .objet(id)
            .foyer(t.foyer_id),
        )
        .await?;
        let t = Self::transmission_une(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(t)
    }

    pub async fn transmissions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<TransmissionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let rows: Vec<LigneTransmission> = sqlx::query_as(&format!(
            "{SELECT_TRANSMISSION} WHERE t.etablissement_id = $1 ORDER BY t.numero DESC LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(dto_transmission).collect())
    }

    async fn transmission_une(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<TransmissionDto, EntDbError> {
        let l: LigneTransmission = sqlx::query_as(&format!(
            "{SELECT_TRANSMISSION} WHERE t.etablissement_id = $1 AND t.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        Ok(dto_transmission(l))
    }

    /// PAY-222 : enregistrer une somme attendue d'un organisme payeur.
    pub async fn organisme_attendre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AttendreOrganismeBody,
    ) -> Result<OrganismeAttenteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let organisme = b.organisme.trim();
        let objet = b.objet.trim();
        if organisme.is_empty()
            || organisme.chars().count() > 120
            || objet.is_empty()
            || objet.chars().count() > 200
        {
            return Err(invalide(
                "organisme (120 caractères) et objet (200 caractères) obligatoires",
            ));
        }
        if !(1..=PLAFOND_ENCAISSE_MAX * 100).contains(&b.montant_centimes) {
            return Err(invalide("montant attendu invalide"));
        }
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let facture_numero = b
            .facture_numero
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let facture = match facture_numero {
            None => None,
            Some(n) => {
                let f: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND numero = $2 AND type_piece = 'facture'
                        AND statut = 'emise' FOR UPDATE",
                )
                .bind(etab)
                .bind(n)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                Some(
                    f.ok_or_else(|| invalide("aucune facture ouverte ne porte ce numéro"))?
                        .0,
                )
            }
        };
        let id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_organisme").await?;
        sqlx::query(
            "INSERT INTO ent_pay_organisme_attente (id, etablissement_id, numero, organisme, objet, montant_centimes, mandatement_attendu_le, cree_par, facture_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(organisme)
        .bind(objet)
        .bind(b.montant_centimes)
        .bind(b.mandatement_attendu_le)
        .bind(actor)
        .bind(facture)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // La relance déjà proposée à la famille sur cette facture perd ce montant, ou s'annule s'il ne reste rien.
        if let Some(f) = facture {
            crate::finances_auto::actualiser_relances_facture(&mut tx, etab, f).await?;
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "organisme.attendre",
                "organisme",
            )
            .objet(id)
            .montant(b.montant_centimes),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(OrganismeAttenteDto {
            id,
            numero,
            organisme: organisme.to_string(),
            objet: objet.to_string(),
            montant_centimes: b.montant_centimes,
            mandatement_attendu_le: b.mandatement_attendu_le,
            recu_le: None,
            facture_numero: facture_numero.map(str::to_string),
            relance_organisme_possible: relance_organisme_possible(
                None,
                b.mandatement_attendu_le,
                aujourd_hui(),
            ),
        })
    }

    /// Pose la réception d'une somme attendue (une fois).
    pub async fn organisme_recu_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let r = sqlx::query("UPDATE ent_pay_organisme_attente SET recu_le = $3 WHERE etablissement_id = $1 AND id = $2 AND recu_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(aujourd_hui())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("somme introuvable ou déjà reçue"));
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "organisme.recu",
                "organisme",
            )
            .objet(id),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn organismes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<OrganismeAttenteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        exiger_public(&mut tx, etab).await?;
        let rows: Vec<(Uuid, i64, String, String, i64, NaiveDate, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
            "SELECT a.id, a.numero, a.organisme, a.objet, a.montant_centimes, a.mandatement_attendu_le, a.recu_le, f.numero
               FROM ent_pay_organisme_attente a
               LEFT JOIN ent_fac_facture f ON f.etablissement_id = a.etablissement_id AND f.id = a.facture_id
              WHERE a.etablissement_id = $1 ORDER BY (a.recu_le IS NOT NULL), a.mandatement_attendu_le, a.numero LIMIT 300",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let jour = aujourd_hui();
        Ok(rows
            .into_iter()
            .map(|r| OrganismeAttenteDto {
                id: r.0,
                numero: r.1,
                organisme: r.2,
                objet: r.3,
                montant_centimes: r.4,
                mandatement_attendu_le: r.5,
                recu_le: r.6,
                facture_numero: r.7,
                relance_organisme_possible: relance_organisme_possible(r.6, r.5, jour),
            })
            .collect())
    }
}

type LigneTransmission = (
    Uuid,
    i64,
    Uuid,
    Option<String>,
    i64,
    i32,
    String,
    DateTime<Utc>,
    Option<String>,
);

const SELECT_TRANSMISSION: &str = "SELECT t.id, t.numero, t.foyer_id, f.libelle, t.montant_centimes, t.nb_pieces, t.statut, t.proposee_le, t.decision_motif
    FROM ent_pay_transmission_comptable t JOIN ent_foyer f ON f.etablissement_id = t.etablissement_id AND f.id = t.foyer_id";

fn dto_transmission(l: LigneTransmission) -> TransmissionDto {
    TransmissionDto {
        id: l.0,
        numero: l.1,
        foyer_id: l.2,
        foyer: nom_foyer(&l.3, l.2),
        montant_centimes: l.4,
        nb_pieces: l.5,
        statut: l.6,
        proposee_le: l.7,
        decision_motif: l.8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_ordonnateur_n_est_jamais_regisseur() {
        assert!(role_ordonnateur("direction"));
        assert!(role_ordonnateur("admin"));
        assert!(!role_ordonnateur("compta"));
        assert!(!role_ordonnateur("administratif"));
    }

    #[test]
    fn decisions_de_l_ordonnateur() {
        assert_eq!(statut_decision("autoriser"), Some("autorisee"));
        assert_eq!(statut_decision("non_valeur"), Some("non_valeur_proposee"));
        assert_eq!(statut_decision("perte"), None);
    }

    #[test]
    fn pas_de_relance_a_l_organisme_avant_le_delai() {
        let attendu = NaiveDate::from_ymd_opt(2027, 1, 10).unwrap();
        let avant = NaiveDate::from_ymd_opt(2027, 1, 10).unwrap();
        let apres = NaiveDate::from_ymd_opt(2027, 1, 11).unwrap();
        assert!(!relance_organisme_possible(None, attendu, avant));
        assert!(relance_organisme_possible(None, attendu, apres));
        assert!(!relance_organisme_possible(Some(avant), attendu, apres));
    }
}
