//! Paiements, lot P9 : porte-monnaie de cantine (`25_PAIEMENTS.md` §15.10 ; PAY-205 à PAY-208 ; R-F20, R-P24, S-177 ; CF-72 ;
//! migration 5512).
//!
//! * Le **solde n'est jamais stocké** : c'est la somme des mouvements (ajout seul). Aucune dérive possible.
//! * **Aucun refus de repas pour solde négatif** (R-F20) : le débit d'un passage s'inscrit toujours ; le plancher et le seuil bas
//!   ne déclenchent que des alertes (événements sans montant). Le débit est idempotent par passage (rejeu sans effet).
//! * Recharge **au guichet** (espèces, chèque, virement) ; le paiement par carte viendra avec P8 (bloqué par le contrat du
//!   prestataire, Q-P1). Une recharge se corrige par une contre-passation motivée, jamais par suppression.
//! * Un **élève ne voit que son solde** (R-P24, CF-72) ; la famille voit le solde et les mouvements des seuls élèves dont elle est
//!   payeuse. Le débit appelé depuis le passage au self est **au mieux** : il ne bloque jamais le repas.
//! * Limite assumée : une recharge en espèces n'alimente pas encore la caisse de l'accueil (P1a) ; le tarif est unique par type
//!   d'activité (ni bourse ni dispense : à venir avec le socle 26).

use chrono::{NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::paiements_porte_monnaie::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, introuvable, invalide, prochain_numero, publier_finance, verrou_foyer,
};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

const MOYENS: [&str; 5] = ["especes", "cheque", "virement", "cb", "autre"];
const KINDS: [&str; 5] = ["midi", "soir", "etude", "garderie", "autre"];

/// État d'un solde au regard du seuil d'alerte et du plancher (pur, testé).
pub fn etat_solde(solde: i64, seuil_bas: i64, plancher: i64) -> EtatSolde {
    if solde < plancher {
        EtatSolde::SousPlancher
    } else if solde < seuil_bas {
        EtatSolde::Bas
    } else {
        EtatSolde::Ok
    }
}

type LignePm = (
    Uuid,
    Uuid,
    String,
    Uuid,
    String,
    i64,
    i64,
    chrono::DateTime<Utc>,
    i64,
);
const SELECT_PM: &str = "SELECT p.id, p.eleve_id, e.prenom || ' ' || e.nom, p.foyer_id, p.categorie, p.seuil_bas_centimes,
        p.plancher_centimes, p.ouvert_le,
        COALESCE((SELECT sum(m.montant_centimes) FROM ent_fin_porte_monnaie_mouvement m
                   WHERE m.etablissement_id = p.etablissement_id AND m.porte_monnaie_id = p.id), 0)::bigint
   FROM ent_fin_porte_monnaie p
   JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id";

fn pm_dto(r: LignePm) -> PorteMonnaieDto {
    PorteMonnaieDto {
        id: r.0,
        eleve_id: r.1,
        eleve_libelle: r.2,
        foyer_id: r.3,
        categorie: r.4,
        etat: etat_solde(r.8, r.5, r.6),
        solde_centimes: r.8,
        seuil_bas_centimes: r.5,
        plancher_centimes: r.6,
        ouvert_le: r.7,
    }
}

async fn solde(conn: &mut PgConnection, etab: Uuid, pm: Uuid) -> Result<i64, EntDbError> {
    let (s,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fin_porte_monnaie_mouvement
          WHERE etablissement_id = $1 AND porte_monnaie_id = $2",
    )
    .bind(etab)
    .bind(pm)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(s)
}

/// Verrouille le porte-monnaie (et son foyer) et rend `(foyer, seuil, plancher, fermé)`.
async fn verrouiller(
    conn: &mut PgConnection,
    etab: Uuid,
    pm: Uuid,
) -> Result<(Uuid, i64, i64, bool), EntDbError> {
    let r: Option<(Uuid, i64, i64, bool)> = sqlx::query_as(
        "SELECT foyer_id, seuil_bas_centimes, plancher_centimes, ferme_le IS NOT NULL FROM ent_fin_porte_monnaie
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(pm)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let r = r.ok_or_else(introuvable)?;
    verrou_foyer(conn, etab, r.0).await?;
    Ok(r)
}

const CLE_DEJA_PRISE: &str = "cette clé d'envoi a déjà servi pour une autre recharge : vérifier les mouvements avant de recommencer";

/// La recharge que cette clé d'envoi a déjà enregistrée, si le contenu est le même ; contenu différent ou recharge annulée : refus.
async fn recharge_deja_envoyee(
    conn: &mut PgConnection,
    etab: Uuid,
    pm: Uuid,
    cle: &str,
    b: &RechargeBody,
    reference: Option<&str>,
) -> Result<Option<MouvementDto>, EntDbError> {
    type Ligne = (
        Uuid,
        String,
        Uuid,
        i64,
        NaiveDate,
        Option<String>,
        Option<String>,
        bool,
    );
    let r: Option<Ligne> = sqlx::query_as(
        "SELECT m.id, m.numero, m.porte_monnaie_id, m.montant_centimes, m.jour, m.moyen, m.reference,
                EXISTS (SELECT 1 FROM ent_fin_porte_monnaie_mouvement c WHERE c.etablissement_id = m.etablissement_id AND c.contre_passe_id = m.id)
           FROM ent_fin_porte_monnaie_mouvement m WHERE m.etablissement_id = $1 AND m.cle_idempotence = $2",
    )
    .bind(etab)
    .bind(cle)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((id, numero, porte_monnaie, montant_centimes, jour, moyen, ref_existante, annulee)) =
        r
    else {
        return Ok(None);
    };
    if porte_monnaie != pm
        || montant_centimes != b.montant_centimes
        || moyen.as_deref() != Some(b.moyen.as_str())
        || ref_existante.as_deref() != reference
        || b.jour.is_some_and(|j| j != jour)
    {
        return Err(conflit(CLE_DEJA_PRISE));
    }
    if annulee {
        return Err(conflit(
            "cette recharge a été enregistrée puis annulée : recommencer la saisie",
        ));
    }
    let solde_apres_centimes = solde(conn, etab, pm).await?;
    Ok(Some(MouvementDto {
        id,
        numero,
        nature: "recharge".into(),
        montant_centimes,
        jour,
        moyen,
        reference: ref_existante,
        motif: None,
        annule: false,
        solde_apres_centimes,
    }))
}

#[allow(clippy::too_many_arguments)]
async fn mouvement_insere(
    conn: &mut PgConnection,
    etab: Uuid,
    pm: Uuid,
    nature: &str,
    montant: i64,
    jour: NaiveDate,
    moyen: Option<&str>,
    reference: Option<&str>,
    passage: Option<Uuid>,
    contre: Option<Uuid>,
    motif: Option<&str>,
    par: Option<Uuid>,
) -> Result<(Uuid, String), EntDbError> {
    mouvement_insere_cle(
        conn, etab, pm, nature, montant, jour, moyen, reference, passage, contre, motif, par, None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn mouvement_insere_cle(
    conn: &mut PgConnection,
    etab: Uuid,
    pm: Uuid,
    nature: &str,
    montant: i64,
    jour: NaiveDate,
    moyen: Option<&str>,
    reference: Option<&str>,
    passage: Option<Uuid>,
    contre: Option<Uuid>,
    motif: Option<&str>,
    par: Option<Uuid>,
    cle: Option<&str>,
) -> Result<(Uuid, String), EntDbError> {
    let n = prochain_numero(conn, etab, "pm_mouvement").await?;
    let numero = format!("M{n:06}");
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fin_porte_monnaie_mouvement (id, etablissement_id, porte_monnaie_id, numero, nature, montant_centimes, jour,
                moyen, reference, passage_id, contre_passe_id, motif, par, cle_idempotence)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
    )
    .bind(id)
    .bind(etab)
    .bind(pm)
    .bind(&numero)
    .bind(nature)
    .bind(montant)
    .bind(jour)
    .bind(moyen)
    .bind(reference)
    .bind(passage)
    .bind(contre)
    .bind(motif)
    .bind(par)
    .bind(cle)
    .execute(&mut *conn)
    .await
    .map_err(|e| if cle.is_some() && crate::finances::est_doublon(&e) { conflit(CLE_DEJA_PRISE) } else { db(e) })?;
    Ok((id, numero))
}

/// Après un mouvement : alerte sans montant si le solde est bas ou sous le plancher (jamais un blocage).
async fn alerter(
    conn: &mut PgConnection,
    etab: Uuid,
    pm: Uuid,
    eleve: Option<Uuid>,
    solde: i64,
    seuil: i64,
    plancher: i64,
    actor: Option<Uuid>,
) -> Result<(), EntDbError> {
    let etat = etat_solde(solde, seuil, plancher);
    if etat != EtatSolde::Ok {
        publier_finance(
            conn,
            etab,
            types::PAIEMENTS_PORTE_MONNAIE_SOLDE_BAS,
            AggregateKind::Bank,
            pm,
            eleve,
            json!({ "porte_monnaie_id": pm, "etat": if etat == EtatSolde::Bas { "bas" } else { "sous_plancher" } }),
            actor,
            Causalite::default(),
        )
        .await?;
    }
    Ok(())
}

impl PgEnt {
    async fn pm_exiger(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, actor, role, a).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Ouvre le porte-monnaie de cantine d'un élève (un seul par élève), rattaché au foyer dont il fait partie.
    pub async fn porte_monnaie_ouvrir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &OuvrirPorteMonnaieBody,
    ) -> Result<PorteMonnaieDto, EntDbError> {
        self.pm_exiger(etab, actor, role, Action::PaiementsEncaisser)
            .await?;
        let seuil = b.seuil_bas_centimes.unwrap_or(500);
        let plancher = b.plancher_centimes.unwrap_or(-1000);
        if !(0..=100_000).contains(&seuil) {
            return Err(invalide("seuil d'alerte entre 0 et 1 000 €"));
        }
        if !(-100_000..=0).contains(&plancher) {
            return Err(invalide("plancher entre -1 000 € et 0"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let lie: Option<(Uuid,)> = sqlx::query_as(
            "SELECT l.id FROM ent_eleve_lien_actif l WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) = $3 LIMIT 1",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .bind(b.foyer_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if lie.is_none() {
            return Err(invalide("cet élève n'est pas rattaché à ce compte"));
        }
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let id = Uuid::new_v4();
        let res = sqlx::query(
            "INSERT INTO ent_fin_porte_monnaie (id, etablissement_id, eleve_id, foyer_id, seuil_bas_centimes, plancher_centimes, ouvert_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(b.foyer_id)
        .bind(seuil)
        .bind(plancher)
        .bind(actor)
        .execute(&mut *tx)
        .await;
        if let Err(e) = res {
            if crate::finances::est_doublon(&e) {
                return Err(conflit("cet élève a déjà un porte-monnaie"));
            }
            return Err(db(e));
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "porte_monnaie.ouvrir",
                "porte_monnaie",
            )
            .objet(id)
            .foyer(b.foyer_id)
            .eleve(b.eleve_id),
        )
        .await?;
        let r: LignePm = sqlx::query_as(&format!(
            "{SELECT_PM} WHERE p.etablissement_id = $1 AND p.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(pm_dto(r))
    }

    /// Les porte-monnaies d'un foyer ou de l'établissement, avec leur solde.
    pub async fn porte_monnaies_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
    ) -> Result<Vec<PorteMonnaieDto>, EntDbError> {
        self.exiger_lecture_paiements(etab, actor, role, foyer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<LignePm> = sqlx::query_as(&format!(
            "{SELECT_PM} WHERE p.etablissement_id = $1 AND ($2::uuid IS NULL OR p.foyer_id = $2) AND p.ferme_le IS NULL
              ORDER BY e.nom, e.prenom LIMIT 500"
        ))
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(pm_dto).collect())
    }

    /// Les élèves rattachés au foyer qui n'ont pas encore de porte-monnaie.
    pub async fn porte_monnaie_eleves_sans_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<Vec<EleveSansPorteMonnaieDto>, EntDbError> {
        self.exiger_lecture_paiements(etab, actor, role, Some(foyer))
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT e.id, e.prenom || ' ' || e.nom FROM ent_eleve_lien_actif l
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
              WHERE l.etablissement_id = $1 AND ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) = $2
                AND NOT EXISTS (SELECT 1 FROM ent_fin_porte_monnaie p WHERE p.etablissement_id = l.etablissement_id AND p.eleve_id = e.id AND p.categorie = 'cantine')
              ORDER BY 2",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| EleveSansPorteMonnaieDto {
                eleve_id: r.0,
                eleve_libelle: r.1,
            })
            .collect())
    }

    /// PAY-205 : recharge au guichet. Journal financier, événement sans montant.
    pub async fn porte_monnaie_recharger_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        pm: Uuid,
        b: &RechargeBody,
    ) -> Result<MouvementDto, EntDbError> {
        self.pm_exiger(etab, actor, role, Action::PaiementsEncaisser)
            .await?;
        if !MOYENS.contains(&b.moyen.as_str()) {
            return Err(invalide("moyen : especes, cheque, virement, cb, autre"));
        }
        if !(1..=100_000_000).contains(&b.montant_centimes) {
            return Err(invalide("montant entre 0,01 € et 1 000 000 €"));
        }
        let jour = b.jour.unwrap_or_else(aujourd_hui);
        if jour > aujourd_hui() {
            return Err(invalide("date dans le futur"));
        }
        // Espèces : jamais antidatées (la caisse du jour fait foi, plafond de la caisse inclus).
        if b.moyen == "especes" && jour != aujourd_hui() {
            return Err(invalide("une recharge en espèces porte la date du jour"));
        }
        let reference = b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if reference.is_some_and(|r| r.chars().count() > 80) {
            return Err(invalide("référence trop longue (80 caractères)"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (foyer, seuil, plancher, ferme) = verrouiller(&mut tx, etab, pm).await?;
        let cle = crate::paiements_reglement::cle_valide(&b.cle_idempotence)?;
        if let Some(c) = &cle {
            if let Some(deja) = recharge_deja_envoyee(&mut tx, etab, pm, c, b, reference).await? {
                tx.commit().await.map_err(db)?;
                return Ok(deja);
            }
        }
        if ferme {
            return Err(conflit("porte-monnaie fermé"));
        }
        // R-P18 (D. 112-3) : le plafond de 1 000 € en espèces par foyer et par jour compte aussi les recharges.
        if b.moyen == "especes" {
            let deja = crate::paiements_caisse::especes_du_jour(&mut tx, etab, foyer, jour).await?;
            if !crate::paiements_caisse::especes_dans_le_plafond(deja, b.montant_centimes) {
                return Err(invalide(crate::paiements_caisse::HORS_PLAFOND_ESPECES));
            }
            let saisi =
                crate::paiements_caisse::especes_saisies_aujourd_hui(&mut tx, etab, foyer).await?;
            if !crate::paiements_caisse::especes_dans_le_plafond(saisi, b.montant_centimes) {
                return Err(invalide(crate::paiements_caisse::HORS_PLAFOND_ESPECES));
            }
        }
        let (id, numero) = mouvement_insere_cle(
            &mut tx,
            etab,
            pm,
            "recharge",
            b.montant_centimes,
            jour,
            Some(&b.moyen),
            reference,
            None,
            None,
            None,
            Some(actor),
            cle.as_deref(),
        )
        .await?;
        let apres = solde(&mut tx, etab, pm).await?;
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_PORTE_MONNAIE_RECHARGE,
            AggregateKind::Bank,
            pm,
            None,
            json!({ "porte_monnaie_id": pm, "mouvement_id": id }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "porte_monnaie.recharger",
                "porte_monnaie",
            )
            .objet(pm)
            .foyer(foyer)
            .montant(b.montant_centimes)
            .detail(&format!("mouvement {numero} ; {}", b.moyen)),
        )
        .await?;
        let _ = (seuil, plancher);
        tx.commit().await.map_err(db)?;
        Ok(MouvementDto {
            id,
            numero,
            nature: "recharge".into(),
            montant_centimes: b.montant_centimes,
            jour,
            moyen: Some(b.moyen.clone()),
            reference: reference.map(str::to_string),
            motif: None,
            annule: false,
            solde_apres_centimes: apres,
        })
    }

    /// Contre-passe une recharge (erreur de saisie, chèque rejeté) : mouvement opposé motivé. Refusée si le solde passerait sous le
    /// plancher : le guichet doit alors traiter la dette autrement, jamais la masquer.
    pub async fn porte_monnaie_annuler_mouvement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        pm: Uuid,
        mvt: Uuid,
        motif: &str,
    ) -> Result<MouvementDto, EntDbError> {
        self.pm_exiger(etab, actor, role, Action::PaiementsAnnuler)
            .await?;
        let motif = motif.trim();
        if !(5..=500).contains(&motif.chars().count()) {
            return Err(invalide("motif de 5 à 500 caractères obligatoire"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (foyer, _seuil, plancher, _) = verrouiller(&mut tx, etab, pm).await?;
        let o: Option<(String, i64)> = sqlx::query_as(
            "SELECT nature, montant_centimes FROM ent_fin_porte_monnaie_mouvement WHERE etablissement_id = $1 AND porte_monnaie_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(pm)
        .bind(mvt)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (nature, montant) = o.ok_or_else(introuvable)?;
        if nature != "recharge" {
            return Err(conflit(
                "seule une recharge se contre-passe (un débit suit le passage au self)",
            ));
        }
        let deja: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_fin_porte_monnaie_mouvement WHERE etablissement_id = $1 AND contre_passe_id = $2",
        )
        .bind(etab)
        .bind(mvt)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if deja.is_some() {
            return Err(conflit("cette recharge est déjà annulée"));
        }
        if solde(&mut tx, etab, pm).await? - montant < plancher {
            return Err(conflit(
                "annulation impossible : le solde passerait sous le plancher",
            ));
        }
        let (id, numero) = mouvement_insere(
            &mut tx,
            etab,
            pm,
            "contre_passation",
            -montant,
            aujourd_hui(),
            None,
            None,
            None,
            Some(mvt),
            Some(motif),
            Some(actor),
        )
        .await?;
        let apres = solde(&mut tx, etab, pm).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "porte_monnaie.annuler_recharge",
                "porte_monnaie",
            )
            .objet(pm)
            .foyer(foyer)
            .montant(montant)
            .motif(motif)
            .detail(&format!("mouvement {numero}")),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(MouvementDto {
            id,
            numero,
            nature: "contre_passation".into(),
            montant_centimes: -montant,
            jour: aujourd_hui(),
            moyen: None,
            reference: None,
            motif: Some(motif.to_string()),
            annule: false,
            solde_apres_centimes: apres,
        })
    }

    /// Les mouvements d'un porte-monnaie, les plus récents d'abord, avec le solde après chacun.
    pub async fn porte_monnaie_mouvements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        pm: Uuid,
    ) -> Result<Vec<MouvementDto>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let foyer: Option<Uuid> = sqlx::query_scalar(
            "SELECT foyer_id FROM ent_fin_porte_monnaie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(pm)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        self.exiger_lecture_paiements(etab, actor, role, foyer)
            .await?;
        let v = mouvements_tx(&mut tx, etab, pm, 200).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Fixe le prix du repas d'un type d'activité (0 : pas de débit).
    pub async fn porte_monnaie_tarif_poser_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &TarifBody,
    ) -> Result<TarifDto, EntDbError> {
        self.pm_exiger(etab, actor, role, Action::PaiementsParametrer)
            .await?;
        if !KINDS.contains(&b.kind.as_str()) {
            return Err(invalide(
                "type d'activité : midi, soir, etude, garderie, autre",
            ));
        }
        if !(0..=100_000).contains(&b.tarif_centimes) {
            return Err(invalide("tarif entre 0 et 1 000 €"));
        }
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query(
            "INSERT INTO ent_fin_porte_monnaie_tarif (etablissement_id, kind, tarif_centimes, modifie_par) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, kind) DO UPDATE SET tarif_centimes = EXCLUDED.tarif_centimes, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(&b.kind)
        .bind(b.tarif_centimes)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "porte_monnaie.tarif",
                "porte_monnaie_tarif",
            )
            .montant(b.tarif_centimes)
            .detail(&b.kind),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(TarifDto {
            kind: b.kind.clone(),
            tarif_centimes: b.tarif_centimes,
        })
    }

    pub async fn porte_monnaie_tarifs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<TarifDto>, EntDbError> {
        self.pm_exiger(etab, actor, role, Action::PaiementsLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT kind, tarif_centimes FROM ent_fin_porte_monnaie_tarif WHERE etablissement_id = $1 ORDER BY kind",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| TarifDto {
                kind: r.0,
                tarif_centimes: r.1,
            })
            .collect())
    }

    /// PAY-206 : **débit à la consommation**, appelé par le passage au self (socle 40). Sans porte-monnaie ou sans tarif : aucun
    /// effet. Idempotent par passage. Ne refuse jamais un repas : l'appelant ignore l'erreur (R-F20). Rend `true` si un débit a été
    /// inscrit.
    pub async fn porte_monnaie_debiter_passage(
        &self,
        etab: Uuid,
        eleve: Uuid,
        passage: Uuid,
        kind: &str,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let pm: Option<(Uuid, i64)> = sqlx::query_as(
            "SELECT p.id, t.tarif_centimes FROM ent_fin_porte_monnaie p
               JOIN ent_fin_porte_monnaie_tarif t ON t.etablissement_id = p.etablissement_id AND t.kind = $3
              WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.categorie = 'cantine' AND p.ferme_le IS NULL AND t.tarif_centimes > 0",
        )
        .bind(etab)
        .bind(eleve)
        .bind(kind)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((pm, tarif)) = pm else {
            tx.commit().await.map_err(db)?;
            return Ok(false);
        };
        let (foyer, seuil, plancher, _) = verrouiller(&mut tx, etab, pm).await?;
        let deja: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_fin_porte_monnaie_mouvement WHERE etablissement_id = $1 AND passage_id = $2 AND nature = 'debit'",
        )
        .bind(etab)
        .bind(passage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if deja.is_some() {
            tx.commit().await.map_err(db)?;
            return Ok(false);
        }
        let (id, _) = mouvement_insere(
            &mut tx,
            etab,
            pm,
            "debit",
            -tarif,
            jour,
            None,
            None,
            Some(passage),
            None,
            None,
            None,
        )
        .await?;
        let apres = solde(&mut tx, etab, pm).await?;
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_PORTE_MONNAIE_DEBIT,
            AggregateKind::Bank,
            pm,
            Some(eleve),
            json!({ "porte_monnaie_id": pm, "mouvement_id": id }),
            None,
            Causalite::default(),
        )
        .await?;
        alerter(&mut tx, etab, pm, Some(eleve), apres, seuil, plancher, None).await?;
        // PAY-208 : la famille est prévenue au moment où le solde **franchit** le seuil, pas à chaque repas suivant. Jamais un refus.
        let etat = etat_solde(apres, seuil, plancher);
        if etat != EtatSolde::Ok && etat != etat_solde(apres + tarif, seuil, plancher) {
            crate::finances::notifier_payeurs(
                &mut tx,
                etab,
                foyer,
                id,
                "fin.porte_monnaie_solde_bas",
                "Porte-monnaie de cantine : solde bas",
                &format!("Il reste {} sur le porte-monnaie de cantine. Pensez à le recharger ; le repas n'est jamais refusé.", crate::finances::euros(apres)),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(true)
    }

    /// Passage annulé : le débit correspondant, s'il existe, est contre-passé (le repas n'a pas eu lieu).
    pub async fn porte_monnaie_rembourser_passage(
        &self,
        etab: Uuid,
        passage: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let d: Option<(Uuid, Uuid, i64)> = sqlx::query_as(
            "SELECT id, porte_monnaie_id, montant_centimes FROM ent_fin_porte_monnaie_mouvement
              WHERE etablissement_id = $1 AND passage_id = $2 AND nature = 'debit'",
        )
        .bind(etab)
        .bind(passage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((mvt, pm, montant)) = d else {
            tx.commit().await.map_err(db)?;
            return Ok(false);
        };
        verrouiller(&mut tx, etab, pm).await?;
        let deja: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_fin_porte_monnaie_mouvement WHERE etablissement_id = $1 AND contre_passe_id = $2",
        )
        .bind(etab)
        .bind(mvt)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if deja.is_some() {
            tx.commit().await.map_err(db)?;
            return Ok(false);
        }
        mouvement_insere(
            &mut tx,
            etab,
            pm,
            "contre_passation",
            -montant,
            aujourd_hui(),
            None,
            None,
            None,
            Some(mvt),
            Some("passage au self annulé"),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(true)
    }

    /// PAY-207 : ce que voit la personne connectée. Un élève : **son solde seul** ; un payeur : solde et derniers mouvements des
    /// seuls élèves dont il est payeur.
    pub async fn mon_porte_monnaie(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<MonPorteMonnaieDto>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let propre: Vec<LignePm> = sqlx::query_as(&format!(
            "{SELECT_PM} JOIN ent_eleve_compte ec ON ec.etablissement_id = p.etablissement_id AND ec.eleve_id = p.eleve_id
              WHERE p.etablissement_id = $1 AND ec.user_id = $2 AND p.ferme_le IS NULL"
        ))
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let famille: Vec<LignePm> = sqlx::query_as(&format!(
            "{SELECT_PM} WHERE p.etablissement_id = $1 AND p.ferme_le IS NULL AND EXISTS (
                SELECT 1 FROM ent_fin_payeur_compte pc WHERE pc.etablissement_id = p.etablissement_id
                   AND pc.foyer_id = p.foyer_id AND pc.user_id = $2)
              ORDER BY e.prenom"
        ))
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for r in famille {
            let id = r.0;
            let d = pm_dto(r);
            // Le motif d'une contre-passation est interne (guichet) : la famille ne le voit pas.
            let mut mouvements = mouvements_tx(&mut tx, etab, id, 30).await?;
            for m in &mut mouvements {
                m.motif = None;
            }
            v.push(MonPorteMonnaieDto {
                eleve_id: d.eleve_id,
                eleve_libelle: d.eleve_libelle,
                solde_centimes: d.solde_centimes,
                etat: d.etat,
                mouvements,
            });
        }
        for r in propre {
            if v.iter().any(|m| m.eleve_id == r.1) {
                continue;
            }
            let d = pm_dto(r);
            // R-P24, CF-72 : l'élève voit son solde, ni les paiements ni les mouvements.
            v.push(MonPorteMonnaieDto {
                eleve_id: d.eleve_id,
                eleve_libelle: d.eleve_libelle,
                solde_centimes: d.solde_centimes,
                etat: d.etat,
                mouvements: Vec::new(),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

async fn mouvements_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    pm: Uuid,
    limite: i64,
) -> Result<Vec<MouvementDto>, EntDbError> {
    let rows: Vec<(Uuid, String, String, i64, NaiveDate, Option<String>, Option<String>, Option<String>, bool, i64)> = sqlx::query_as(
        "SELECT x.id, x.numero, x.nature, x.montant_centimes, x.jour, x.moyen, x.reference, x.motif, x.annule, x.apres FROM (
            SELECT m.id, m.numero, m.nature, m.montant_centimes, m.jour, m.moyen, m.reference, m.motif,
                   EXISTS (SELECT 1 FROM ent_fin_porte_monnaie_mouvement c WHERE c.etablissement_id = m.etablissement_id AND c.contre_passe_id = m.id) AS annule,
                   sum(m.montant_centimes) OVER (ORDER BY m.cree_le, m.id)::bigint AS apres, m.cree_le, m.id AS tri
              FROM ent_fin_porte_monnaie_mouvement m WHERE m.etablissement_id = $1 AND m.porte_monnaie_id = $2) x
          ORDER BY x.cree_le DESC, x.tri DESC LIMIT $3",
    )
    .bind(etab)
    .bind(pm)
    .bind(limite)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| MouvementDto {
            id: r.0,
            numero: r.1,
            nature: r.2,
            montant_centimes: r.3,
            jour: r.4,
            moyen: r.5,
            reference: r.6,
            motif: r.7,
            annule: r.8,
            solde_apres_centimes: r.9,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_etat_suit_le_seuil_et_le_plancher() {
        assert_eq!(etat_solde(2_000, 500, -1_000), EtatSolde::Ok);
        assert_eq!(etat_solde(500, 500, -1_000), EtatSolde::Ok);
        assert_eq!(etat_solde(499, 500, -1_000), EtatSolde::Bas);
        assert_eq!(etat_solde(-1_000, 500, -1_000), EtatSolde::Bas);
        assert_eq!(etat_solde(-1_001, 500, -1_000), EtatSolde::SousPlancher);
    }
}
