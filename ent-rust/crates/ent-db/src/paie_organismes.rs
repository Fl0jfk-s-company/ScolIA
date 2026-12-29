//! Socle 49 (paie), RH19 (RHP-304) : **paiement des organismes** (URSSAF, retraite, prévoyance, complémentaire santé, PAS).
//!
//! * Le montant est lu aux lignes des bulletins d'un calcul **validé** puis figé : parts salariales et patronales, réductions
//!   déduites ; les familles sont celles de la table DSN (`ent_dsn::codes`), toute autre rubrique va à l'URSSAF (hypothèse
//!   **À CONFIRMER**).
//! * Deux personnes (`paie.payer`) : préparer puis valider avec le mot de passe ; fichier pain.001 scellé pour un virement ;
//!   **aucun envoi** à une banque. Un seul règlement vivant par calcul et par famille. L'écriture part en brouillard (R-CG1).
//! * R-RH58 : le prélèvement à la source n'est montré et préparé que par qui voit les montants d'impôt.

use crate::champs_chiffres::ChampsSensibles;
use crate::comptabilite::entite_id;
use crate::comptabilite_paiements::{generer_pain001, LigneVirement, Pain001};
use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser;
use crate::paie_rh13a::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::paie_rh::{iban_masque, iban_valide};
use ent_auth::Action;
use ent_paie as paie;
use ent_types::comptabilite::{LigneOdBody, SaisirOdBody};
use ent_types::paie_complements::*;
use ent_types::paie_virements::FichierNetsDto;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

const T: &str = "ent_paie_organisme_reglement";
const T_EMETTEUR: &str = "ent_cg_virement_emetteur";
pub(crate) const FAMILLES: [&str; 5] = ["urssaf", "retraite", "prevoyance", "mutuelle", "pas"];

fn coffre() -> ChampsSensibles {
    ChampsSensibles::depuis_env()
}

/// Famille créancière d'une rubrique de cotisation ou de réduction.
pub(crate) fn famille_de(rubrique: &str) -> &'static str {
    ent_dsn::codes::CODES_PROPOSES
        .iter()
        .find(|c| c.0 == rubrique)
        .map_or("urssaf", |c| c.2.code())
}

/// Montants dus par famille d'un calcul (les montants nuls ou négatifs sont écartés).
async fn dus(
    conn: &mut PgConnection,
    etab: Uuid,
    calcul: Uuid,
) -> Result<BTreeMap<&'static str, i64>, EntDbError> {
    let l: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT l.rubrique, l.nature, (COALESCE(sum(l.montant_sal_centimes), 0) + COALESCE(sum(l.montant_pat_centimes), 0))::BIGINT \
           FROM ent_paie_bulletin_ligne l JOIN ent_paie_bulletin b ON b.etablissement_id = l.etablissement_id AND b.id = l.bulletin_id \
          WHERE b.etablissement_id = $1 AND b.calcul_id = $2 AND (l.nature IN ('cotisation', 'reduction') OR l.rubrique = $3) \
          GROUP BY l.rubrique, l.nature",
    )
    .bind(etab)
    .bind(calcul)
    .bind(paie::catalogue::PAS)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut t: BTreeMap<&'static str, i64> = BTreeMap::new();
    for (rubrique, _, montant) in l {
        let f = if rubrique == paie::catalogue::PAS {
            "pas"
        } else {
            famille_de(&rubrique)
        };
        *t.entry(f).or_insert(0) += montant;
    }
    t.retain(|_, m| *m > 0);
    Ok(t)
}

#[derive(sqlx::FromRow)]
struct Brut {
    id: Uuid,
    calcul_id: Uuid,
    annee: i32,
    mois: i32,
    famille: String,
    montant_centimes: i64,
    mode: String,
    echeance: NaiveDate,
    beneficiaire: String,
    reference: String,
    iban_masque: Option<String>,
    etat: String,
    paye_le: Option<NaiveDate>,
    ecriture_id: Option<Uuid>,
    annule_motif: Option<String>,
    prepare_par: Uuid,
}

const SELECT: &str = "SELECT r.id, r.calcul_id, k.annee, k.mois, r.famille, r.montant_centimes, r.mode, r.echeance, r.beneficiaire, \
    r.reference, r.iban_masque, r.etat, r.paye_le, r.ecriture_id, r.annule_motif, r.prepare_par \
    FROM ent_paie_organisme_reglement r JOIN ent_paie_calcul k ON k.etablissement_id = r.etablissement_id AND k.id = r.calcul_id";

fn dto(b: Brut, actor: Uuid, voit_impot: bool) -> ReglementOrganismeDto {
    let cache = b.famille == "pas" && !voit_impot;
    ReglementOrganismeDto {
        id: b.id,
        calcul_id: b.calcul_id,
        annee: b.annee,
        mois: b.mois,
        famille: b.famille,
        montant_centimes: if cache { 0 } else { b.montant_centimes },
        mode: b.mode,
        echeance: b.echeance,
        beneficiaire: b.beneficiaire,
        reference: b.reference,
        iban_masque: b.iban_masque,
        etat: b.etat,
        paye_le: b.paye_le,
        ecriture_id: b.ecriture_id,
        annule_motif: b.annule_motif,
        prepare_par_moi: b.prepare_par == actor,
    }
}

async fn lire(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Brut, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT} WHERE r.etablissement_id = $1 AND r.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn verrou(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('paie_organisme:' || $1::text, 0))")
        .bind(etab)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

impl PgEnt {
    async fn organisme_exiger(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaiePayer)
            .await?;
        self.paie_voit_impot(etab, actor, role).await
    }

    /// Ce qui reste dû aux organismes et les règlements (`paie.payer`).
    pub async fn paie_organismes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<OrganismesDto, EntDbError> {
        let voit = self.organisme_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let calculs: Vec<(Uuid, i32, i32, String)> = sqlx::query_as(
            "SELECT k.id, k.annee, k.mois, e.raison_sociale FROM ent_paie_calcul k \
               JOIN ent_rh_employeur e ON e.etablissement_id = k.etablissement_id AND e.id = k.employeur_id \
              WHERE k.etablissement_id = $1 AND k.etat = 'valide' ORDER BY k.annee DESC, k.mois DESC, k.id LIMIT 24",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut a_payer = Vec::new();
        for (calcul_id, annee, mois, employeur) in calculs {
            let couverts: Vec<String> = sqlx::query_scalar(
                "SELECT famille FROM ent_paie_organisme_reglement WHERE etablissement_id = $1 AND calcul_id = $2 AND etat <> 'annule'",
            )
            .bind(etab)
            .bind(calcul_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (famille, montant) in dus(&mut tx, etab, calcul_id).await? {
                if couverts.iter().any(|c| c == famille) {
                    continue;
                }
                a_payer.push(OrganismeAPayerDto {
                    calcul_id,
                    annee,
                    mois,
                    employeur: employeur.clone(),
                    famille: famille.to_string(),
                    montant_centimes: if famille == "pas" && !voit {
                        0
                    } else {
                        montant
                    },
                });
            }
        }
        let l: Vec<Brut> = sqlx::query_as(&format!(
            "{SELECT} WHERE r.etablissement_id = $1 ORDER BY r.prepare_le DESC, r.id LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(OrganismesDto {
            a_payer,
            reglements: l.into_iter().map(|b| dto(b, actor, voit)).collect(),
        })
    }

    pub async fn paie_organisme_preparer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &PreparerReglementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ReglementOrganismeDto, EntDbError> {
        let voit = self.organisme_exiger(etab, actor, role).await?;
        if !FAMILLES.contains(&s.famille.as_str()) {
            return Err(refus("organisme inconnu"));
        }
        if s.famille == "pas" && !voit {
            return Err(EntDbError::Forbidden);
        }
        if !matches!(s.mode.as_str(), "prelevement" | "virement") {
            return Err(refus("mode : prélèvement ou virement"));
        }
        let beneficiaire = s.beneficiaire.trim();
        let reference = s.reference.trim();
        if !(2..=70).contains(&beneficiaire.chars().count())
            || !(1..=35).contains(&reference.chars().count())
            || beneficiaire.chars().any(char::is_control)
            || reference.chars().any(char::is_control)
        {
            return Err(refus(
                "bénéficiaire (2 à 70) et référence (1 à 35 caractères) obligatoires",
            ));
        }
        let iban = match (s.mode.as_str(), s.iban.as_deref().map(str::trim)) {
            ("virement", Some(x)) if !x.is_empty() => Some(iban_valide(x).map_err(refus)?),
            ("virement", _) => {
                return Err(refus("IBAN de l'organisme obligatoire pour un virement"))
            }
            _ => None,
        };
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_paie_calcul WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(s.calcul_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if etat.ok_or_else(introuvable)? != "valide" {
            return Err(conflit(
                "les organismes ne se paient que depuis un calcul validé",
            ));
        }
        let montant = dus(&mut tx, etab, s.calcul_id)
            .await?
            .get(s.famille.as_str())
            .copied()
            .ok_or_else(|| conflit("rien n'est dû à cet organisme pour ce calcul"))?;
        let scelle = iban
            .as_deref()
            .map(|i| coffre().sceller(T, "iban_chiffre", id, i))
            .transpose()
            .map_err(EntDbError::Domain)?;
        sqlx::query(
            "INSERT INTO ent_paie_organisme_reglement (id, etablissement_id, calcul_id, famille, montant_centimes, mode, \
                    echeance, beneficiaire, reference, iban_chiffre, iban_masque, prepare_par, prepare_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.calcul_id)
        .bind(&s.famille)
        .bind(montant)
        .bind(&s.mode)
        .bind(s.echeance)
        .bind(beneficiaire)
        .bind(reference)
        .bind(scelle)
        .bind(iban.as_deref().map(iban_masque))
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("un règlement est déjà en cours pour cet organisme et ce mois")
            }
            e => db(e),
        })?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "organisme_reglement_prepare",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        let b = lire(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(b, actor, voit))
    }

    /// Valide (une autre personne, mot de passe confirmé) ; produit le fichier d'un virement.
    pub async fn paie_organisme_valider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &MotDePasseBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ReglementOrganismeDto, EntDbError> {
        let voit = self.organisme_exiger(etab, actor, role).await?;
        self.verifier_mot_de_passe_actuel(etab, actor, &s.mot_de_passe)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let b = lire(&mut tx, etab, id).await?;
        if b.etat != "prepare" {
            return Err(conflit("seul un règlement préparé se valide"));
        }
        if crate::individu::meme_individu(&mut tx, etab, b.prepare_par, actor).await? {
            return Err(conflit(
                "la personne qui a préparé le règlement ne le valide pas",
            ));
        }
        let (mut fichier, mut sha) = (None, None);
        if b.mode == "virement" {
            if b.echeance < maintenant.date_naive() {
                return Err(conflit(
                    "la date d'échéance est passée : annuler et refaire",
                ));
            }
            let c = coffre();
            let scelle: String = sqlx::query_scalar(
                "SELECT iban_chiffre FROM ent_paie_organisme_reglement WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let iban = c
                .ouvrir(T, "iban_chiffre", id, &scelle)
                .map_err(EntDbError::Domain)?;
            let entite = entite_id(&mut tx, etab).await?;
            let emetteur: Option<(Uuid, String, Option<String>, String)> = sqlx::query_as(
                "SELECT id, iban_chiffre, bic_chiffre, titulaire_chiffre FROM ent_cg_virement_emetteur \
                  WHERE etablissement_id = $1 AND entite_id = $2 AND actif",
            )
            .bind(etab)
            .bind(entite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let (eid, iban_s, bic_s, tit_s) = emetteur
                .ok_or_else(|| conflit("compte émetteur non défini (comptabilité, paramétrage)"))?;
            let debiteur_iban = c
                .ouvrir(T_EMETTEUR, "iban_chiffre", eid, &iban_s)
                .map_err(EntDbError::Domain)?;
            let debiteur_bic = bic_s
                .map(|x| c.ouvrir(T_EMETTEUR, "bic_chiffre", eid, &x))
                .transpose()
                .map_err(EntDbError::Domain)?;
            let debiteur_nom = c
                .ouvrir(T_EMETTEUR, "titulaire_chiffre", eid, &tit_s)
                .map_err(EntDbError::Domain)?;
            let cree: String = sqlx::query_scalar(
                "SELECT to_char($1::timestamptz AT TIME ZONE 'Europe/Paris', 'YYYY-MM-DD\"T\"HH24:MI:SS')",
            )
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let court = id.simple().to_string()[..8].to_string();
            let numero = format!("ORG-{}{:02}-{court}", b.annee, b.mois);
            let contenu = generer_pain001(&Pain001 {
                message_id: numero.clone(),
                cree_dt_tm: cree,
                initiateur: debiteur_nom.clone(),
                date_execution: b.echeance,
                debiteur_nom,
                debiteur_iban,
                debiteur_bic,
                lignes: vec![LigneVirement {
                    end_to_end_id: numero,
                    montant_centimes: b.montant_centimes,
                    nom: b.beneficiaire.clone(),
                    iban,
                    bic: None,
                    libelle: b.reference.clone(),
                }],
            });
            let mut h = Sha256::new();
            h.update(contenu.as_bytes());
            sha = Some(
                h.finalize()
                    .iter()
                    .map(|x| format!("{x:02x}"))
                    .collect::<String>(),
            );
            fichier = Some(
                c.sceller(T, "fichier_chiffre", id, &contenu)
                    .map_err(EntDbError::Domain)?,
            );
        }
        sqlx::query(
            "UPDATE ent_paie_organisme_reglement SET etat = 'valide', valide_par = $3, valide_le = $4, fichier_chiffre = $5, \
                    fichier_sha256 = $6 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .bind(fichier)
        .bind(sha)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "organisme_reglement_valide",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        let b = lire(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(b, actor, voit))
    }

    /// Le fichier d'un virement validé ; chaque téléchargement est journalisé.
    pub async fn paie_organisme_fichier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FichierNetsDto, EntDbError> {
        let voit = self.organisme_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let b = lire(&mut tx, etab, id).await?;
        if b.famille == "pas" && !voit {
            return Err(EntDbError::Forbidden);
        }
        if !matches!(b.etat.as_str(), "valide" | "paye") || b.mode != "virement" {
            return Err(conflit("le fichier n'existe que pour un virement validé"));
        }
        let (scelle, sha): (String, String) = sqlx::query_as(
            "SELECT fichier_chiffre, fichier_sha256 FROM ent_paie_organisme_reglement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let contenu = coffre()
            .ouvrir(T, "fichier_chiffre", id, &scelle)
            .map_err(EntDbError::Domain)?;
        sqlx::query("UPDATE ent_paie_organisme_reglement SET telecharge_le = COALESCE(telecharge_le, $3) WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "organisme_fichier_telecharge",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(FichierNetsDto {
            nom: format!("organisme-{}-{}{:02}.xml", b.famille, b.annee, b.mois),
            sha256: sha,
            contenu,
        })
    }

    /// Constate que l'organisme a été payé (prélèvement passé ou virement remis).
    pub async fn paie_organisme_payer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &PayerReglementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ReglementOrganismeDto, EntDbError> {
        let voit = self.organisme_exiger(etab, actor, role).await?;
        if s.paye_le > maintenant.date_naive() {
            return Err(refus("la date de paiement n'est pas future"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        if lire(&mut tx, etab, id).await?.etat != "valide" {
            return Err(conflit("seul un règlement validé se constate payé"));
        }
        sqlx::query("UPDATE ent_paie_organisme_reglement SET etat = 'paye', paye_le = $3, paye_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(s.paye_le)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "organisme_reglement_paye",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        let b = lire(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(b, actor, voit))
    }

    pub async fn paie_organisme_annuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &MotifAnnulationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ReglementOrganismeDto, EntDbError> {
        let voit = self.organisme_exiger(etab, actor, role).await?;
        let motif = s.motif.trim();
        if !(5..=300).contains(&motif.chars().count()) {
            return Err(refus("motif d'annulation : 5 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        if !matches!(
            lire(&mut tx, etab, id).await?.etat.as_str(),
            "prepare" | "valide"
        ) {
            return Err(conflit("ce règlement ne s'annule plus"));
        }
        sqlx::query("UPDATE ent_paie_organisme_reglement SET etat = 'annule', annule_par = $3, annule_le = $4, annule_motif = $5 \
                      WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "organisme_reglement_annule",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        let b = lire(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(b, actor, voit))
    }

    /// Écriture de paiement en **brouillard** : débit de la dette de l'organisme, crédit de la banque (R-CG1).
    pub async fn paie_organisme_comptabiliser_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ReglementOrganismeDto, EntDbError> {
        let voit = self.organisme_exiger(etab, actor, role).await?;
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let b = lire(&mut tx, etab, id).await?;
        let Some(paye_le) = b.paye_le else {
            return Err(conflit(
                "l'écriture de paiement suit le constat du paiement",
            ));
        };
        if b.ecriture_id.is_some() {
            return Err(conflit("l'écriture de ce règlement existe déjà"));
        }
        let role_compte = match b.famille.as_str() {
            "urssaf" => "dette_urssaf",
            "pas" => "dette_pas",
            _ => "dette_autres_organismes",
        };
        let choisi: Option<String> = sqlx::query_scalar(
            "SELECT compte_numero FROM ent_paie_compte_schema WHERE etablissement_id = $1 AND role = $2",
        )
        .bind(etab)
        .bind(role_compte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let compte = choisi.unwrap_or_else(|| {
            paie::ecritures::ROLES
                .iter()
                .find(|r| r.0 == role_compte)
                .map(|r| r.1.to_string())
                .unwrap_or_default()
        });
        let entite = entite_id(&mut tx, etab).await?;
        let tiers =
            crate::paie_rh19c::tiers_agrege(&mut tx, etab, entite, &compte, maintenant).await?;
        let ligne = |compte: &str, tiers_id, debit, credit| LigneOdBody {
            compte_numero: compte.to_string(),
            section_activite_id: None,
            tiers_id,
            libelle: None,
            debit_centimes: debit,
            credit_centimes: credit,
            echeance: None,
        };
        let corps = SaisirOdBody {
            journal_code: Some("BQ1".into()),
            date_ecriture: paye_le,
            date_piece: Some(paye_le),
            piece_ref: Some(b.reference.clone()),
            libelle: format!("Paiement {} {:02}/{}", b.famille, b.mois, b.annee),
            lignes: vec![
                ligne(&compte, tiers, b.montant_centimes, 0),
                ligne("512000", None, 0, b.montant_centimes),
            ],
        };
        let e = self
            .cg_saisir_od_tx(&mut tx, etab, actor, &corps, maintenant)
            .await?;
        sqlx::query("UPDATE ent_paie_organisme_reglement SET ecriture_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(e.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "organisme_reglement_comptabilise",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        let b = lire(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(b, actor, voit))
    }
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    #[test]
    fn les_familles_suivent_la_table_dsn() {
        assert_eq!(famille_de("csg_deductible"), "urssaf");
        assert_eq!(famille_de("ceg_t1"), "retraite");
        assert_eq!(famille_de("prevoyance"), "prevoyance");
        assert_eq!(famille_de("mutuelle"), "mutuelle");
        assert_eq!(famille_de("contribution_rupture"), "urssaf");
        for c in ent_dsn::codes::CODES_PROPOSES {
            assert!(FAMILLES.contains(&c.2.code()));
        }
    }
}
