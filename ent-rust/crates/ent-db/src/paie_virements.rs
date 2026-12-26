//! Socle 49 (paie), lot RH19d : **virement des salaires**, **IBAN demandé par le salarié** (`49_PAIE.md` ; RHP-135, RHP-290,
//! R-RH9, Q-RH10, R-CG23).
//!
//! * Le lot part d'un calcul **validé** ; net à payer des bulletins ; un salarié sans IBAN validé est **nommé et écarté**.
//! * **Deux personnes** (`paie.payer`) : la préparatrice ne valide pas ; le validateur n'est ni bénéficiaire du lot ni
//!   l'auteur d'une demande d'IBAN payé ; il confirme son mot de passe.
//! * **Jamais deux fois** le même bulletin (index unique sur les lignes vivantes).
//! * Fichier pain.001 (générateur du socle 48) produit à la validation, scellé, téléchargé à l'identique. **Aucun envoi à une
//!   banque.** La remise se constate ; l'écriture 421 / 512 part ensuite **en brouillard** (R-CG1).

use crate::champs_chiffres::ChampsSensibles;
use crate::comptabilite::entite_id;
use crate::comptabilite_paiements::{generer_pain001, jour_ouvre, LigneVirement, Pain001};
use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser;
use crate::paie_rh13a::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::paie_rh::iban_valide;
use ent_auth::Action;
use ent_paie as paie;
use ent_types::comptabilite::{LigneOdBody, SaisirOdBody};
use ent_types::paie_rh::DemanderIbanBody;
use ent_types::paie_virements::*;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

const T_LOT: &str = "ent_paie_virement_lot";
const T_LIGNE: &str = "ent_paie_virement_ligne";
const T_SALARIE: &str = "ent_rh_salarie";
const T_DEMANDE: &str = "ent_rh_salarie_iban_demande";
const T_EMETTEUR: &str = "ent_cg_virement_emetteur";

fn coffre() -> ChampsSensibles {
    ChampsSensibles::depuis_env()
}

fn sha256_hex(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(sqlx::FromRow)]
struct LotBrut {
    id: Uuid,
    numero: String,
    calcul_id: Uuid,
    annee: i32,
    mois: i32,
    employeur: String,
    etat: String,
    date_execution: NaiveDate,
    total_centimes: i64,
    nb_paiements: i32,
    prepare_par: Uuid,
    prepare_le: DateTime<Utc>,
    valide_le: Option<DateTime<Utc>>,
    telecharge_le: Option<DateTime<Utc>>,
    remis_le: Option<DateTime<Utc>>,
    ecriture_id: Option<Uuid>,
    annule_motif: Option<String>,
}

const SELECT_LOT: &str = "SELECT l.id, l.numero, l.calcul_id, k.annee, k.mois, e.raison_sociale AS employeur, l.etat, \
    l.date_execution, l.total_centimes, l.nb_paiements, l.prepare_par, l.prepare_le, l.valide_le, l.telecharge_le, l.remis_le, \
    l.ecriture_id, l.annule_motif FROM ent_paie_virement_lot l \
    JOIN ent_paie_calcul k ON k.etablissement_id = l.etablissement_id AND k.id = l.calcul_id \
    JOIN ent_rh_employeur e ON e.etablissement_id = k.etablissement_id AND e.id = k.employeur_id";

fn lot_dto(b: LotBrut, actor: Uuid) -> LotNetsDto {
    LotNetsDto {
        id: b.id,
        numero: b.numero,
        calcul_id: b.calcul_id,
        annee: b.annee,
        mois: b.mois,
        employeur: b.employeur,
        etat: b.etat,
        date_execution: b.date_execution,
        total_centimes: b.total_centimes,
        nb_paiements: b.nb_paiements,
        prepare_le: b.prepare_le,
        valide_le: b.valide_le,
        telecharge_le: b.telecharge_le,
        remis_le: b.remis_le,
        ecriture_id: b.ecriture_id,
        annule_motif: b.annule_motif,
        prepare_par_moi: b.prepare_par == actor,
    }
}

async fn lot_lu(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    id: Uuid,
) -> Result<LotNetsDto, EntDbError> {
    let b: Option<LotBrut> = sqlx::query_as(&format!(
        "{SELECT_LOT} WHERE l.etablissement_id = $1 AND l.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lot_dto(b.ok_or_else(introuvable)?, actor))
}

async fn detail(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    id: Uuid,
) -> Result<LotNetsDetailDto, EntDbError> {
    let lot = lot_lu(conn, etab, actor, id).await?;
    let lignes: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT btrim(coalesce(p.prenom, '') || ' ' || p.nom), g.montant_centimes, g.iban_masque \
           FROM ent_paie_virement_ligne g \
           JOIN ent_rh_salarie s ON s.etablissement_id = g.etablissement_id AND s.id = g.salarie_id \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE g.etablissement_id = $1 AND g.lot_id = $2 ORDER BY g.rang",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(LotNetsDetailDto {
        lot,
        lignes: lignes
            .into_iter()
            .map(|(salarie_nom, montant_centimes, iban)| LigneNetDto {
                salarie_nom,
                montant_centimes,
                iban_masque: Some(iban),
                motif: None,
                changement_en_attente: false,
            })
            .collect(),
    })
}

#[derive(sqlx::FromRow)]
struct Bulletin {
    id: Uuid,
    salarie_id: Uuid,
    nom: String,
    net: i64,
    iban_chiffre: Option<String>,
    iban_masque: Option<String>,
    attente: bool,
    deja: bool,
}

/// Bulletins d'un calcul, avec l'IBAN validé du salarié et ce qui les écarte.
async fn bulletins(
    conn: &mut PgConnection,
    etab: Uuid,
    calcul: Uuid,
) -> Result<Vec<Bulletin>, EntDbError> {
    sqlx::query_as(
        "SELECT b.id, b.salarie_id, btrim(coalesce(p.prenom, '') || ' ' || p.nom) AS nom, b.net_a_payer_centimes AS net, \
                s.iban_chiffre, s.iban_masque, \
                EXISTS (SELECT 1 FROM ent_rh_salarie_iban_demande d WHERE d.etablissement_id = b.etablissement_id \
                          AND d.salarie_id = s.id AND d.etat = 'en_attente') AS attente, \
                EXISTS (SELECT 1 FROM ent_paie_virement_ligne g WHERE g.etablissement_id = b.etablissement_id \
                          AND g.bulletin_id = b.id AND g.actif) AS deja \
           FROM ent_paie_bulletin b \
           JOIN ent_rh_salarie s ON s.etablissement_id = b.etablissement_id AND s.id = b.salarie_id \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE b.etablissement_id = $1 AND b.calcul_id = $2 ORDER BY nom, b.id",
    )
    .bind(etab)
    .bind(calcul)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// L'IBAN en clair d'un bulletin à payer, ou le motif qui l'écarte.
fn iban_ou_motif(b: &Bulletin) -> Result<Result<String, &'static str>, EntDbError> {
    if b.deja {
        return Ok(Err("deja_prevu"));
    }
    if b.net <= 0 {
        return Ok(Err("net_nul"));
    }
    let Some(scelle) = &b.iban_chiffre else {
        return Ok(Err("sans_iban"));
    };
    let clair = coffre()
        .ouvrir(T_SALARIE, "iban_chiffre", b.salarie_id, scelle)
        .map_err(EntDbError::Domain)?;
    Ok(iban_valide(&clair).map_err(|_| "iban_invalide"))
}

fn ligne_vue(b: &Bulletin, motif: Option<&str>) -> LigneNetDto {
    LigneNetDto {
        salarie_nom: b.nom.clone(),
        montant_centimes: b.net,
        iban_masque: b.iban_masque.clone(),
        motif: motif.map(str::to_string),
        changement_en_attente: b.attente,
    }
}

async fn verrou(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('paie_virement:' || $1::text, 0))")
        .bind(etab)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn etat_verrouille(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(String, Uuid), EntDbError> {
    let l: Option<(String, Uuid)> = sqlx::query_as(
        "SELECT etat, prepare_par FROM ent_paie_virement_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    l.ok_or_else(introuvable)
}

impl PgEnt {
    async fn exiger_payer(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaiePayer).await
    }

    /// Calculs validés qui restent à payer (avec les écartés nommés) et lots (`paie.payer`).
    /// R-RH58 : le net de chacun permet de retrouver son impôt. Sans `paie.calculer`, le lot montre les bénéficiaires, leurs IBAN
    /// masqués et le total, pas les montants par personne (rendus à zéro).
    async fn masquer_nets(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lignes: &mut [LigneNetDto],
    ) -> Result<(), EntDbError> {
        if !self.paie_voit_impot(etab, actor, role).await? {
            for l in lignes {
                l.montant_centimes = 0;
            }
        }
        Ok(())
    }

    pub async fn paie_virements_nets_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<VirementsNetsDto, EntDbError> {
        self.exiger_payer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let valides: Vec<(Uuid, i32, i32, String)> = sqlx::query_as(
            "SELECT k.id, k.annee, k.mois, e.raison_sociale FROM ent_paie_calcul k \
               JOIN ent_rh_employeur e ON e.etablissement_id = k.etablissement_id AND e.id = k.employeur_id \
              WHERE k.etablissement_id = $1 AND k.etat = 'valide' AND EXISTS (SELECT 1 FROM ent_paie_bulletin b \
                    WHERE b.etablissement_id = k.etablissement_id AND b.calcul_id = k.id AND b.net_a_payer_centimes > 0 \
                      AND NOT EXISTS (SELECT 1 FROM ent_paie_virement_ligne g WHERE g.etablissement_id = b.etablissement_id \
                                        AND g.bulletin_id = b.id AND g.actif)) \
              ORDER BY k.annee DESC, k.mois DESC, k.id LIMIT 24",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut calculs = Vec::new();
        for (calcul_id, annee, mois, employeur) in valides {
            let (mut a_payer, mut ecartes, mut total) = (Vec::new(), Vec::new(), 0i64);
            for b in bulletins(&mut tx, etab, calcul_id).await? {
                match iban_ou_motif(&b)? {
                    Ok(_) => {
                        total += b.net;
                        a_payer.push(ligne_vue(&b, None));
                    }
                    Err("deja_prevu") => {}
                    Err(m) => ecartes.push(ligne_vue(&b, Some(m))),
                }
            }
            self.masquer_nets(etab, actor, role, &mut a_payer).await?;
            self.masquer_nets(etab, actor, role, &mut ecartes).await?;
            calculs.push(CalculAPayerDto {
                calcul_id,
                annee,
                mois,
                employeur,
                a_payer,
                ecartes,
                total_centimes: total,
            });
        }
        let lots: Vec<LotBrut> = sqlx::query_as(&format!(
            "{SELECT_LOT} WHERE l.etablissement_id = $1 ORDER BY l.prepare_le DESC, l.numero LIMIT 100"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(VirementsNetsDto {
            calculs,
            lots: lots.into_iter().map(|b| lot_dto(b, actor)).collect(),
        })
    }

    pub async fn paie_lot_nets_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<LotNetsDetailDto, EntDbError> {
        self.exiger_payer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut d = detail(&mut tx, etab, actor, lot).await?;
        self.masquer_nets(etab, actor, role, &mut d.lignes).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Prépare le lot d'un calcul validé : une ligne par bulletin payable.
    pub async fn paie_lot_nets_preparer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        corps: &PreparerLotNetsBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LotNetsDetailDto, EntDbError> {
        self.exiger_payer(etab, actor, role).await?;
        let aujourdhui = maintenant.date_naive();
        let date_execution = match corps.date_execution {
            Some(d) if d < aujourdhui => return Err(refus("date d'exécution passée")),
            Some(d) if jour_ouvre(d) != d => {
                return Err(refus(
                    "date d'exécution : un jour ouvré (ni samedi ni dimanche)",
                ))
            }
            Some(d) => d,
            None => jour_ouvre(aujourdhui + Duration::days(1)),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let k: Option<(i32, i32, String)> = sqlx::query_as(
            "SELECT annee, mois, etat FROM ent_paie_calcul WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(corps.calcul_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee, mois, etat) = k.ok_or_else(introuvable)?;
        if etat != "valide" {
            return Err(conflit("les nets ne se virent que depuis un calcul validé"));
        }
        let entite = entite_id(&mut tx, etab).await?;
        let emetteur: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_virement_emetteur WHERE etablissement_id = $1 AND entite_id = $2 AND actif",
        )
        .bind(etab)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let emetteur = emetteur
            .ok_or_else(|| conflit("compte émetteur non défini (comptabilité, paramétrage)"))?;
        let mut retenus = Vec::new();
        for b in bulletins(&mut tx, etab, corps.calcul_id).await? {
            if let Ok(iban) = iban_ou_motif(&b)? {
                retenus.push((b, iban));
            }
        }
        if retenus.is_empty() {
            return Err(conflit(
                "aucun net à virer : déjà prévu, ou aucun salarié avec un IBAN validé",
            ));
        }
        if retenus.len() > 1000 {
            return Err(refus("un lot compte 1000 paiements au plus"));
        }
        let total: i64 = retenus.iter().map(|(b, _)| b.net).sum();
        let id = Uuid::new_v4();
        let court = id.simple().to_string()[..8].to_string();
        let numero = format!("PAIE-{annee}{mois:02}-{court}");
        sqlx::query(
            "INSERT INTO ent_paie_virement_lot (id, etablissement_id, numero, calcul_id, emetteur_id, date_execution, \
                    total_centimes, nb_paiements, prepare_par, prepare_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(corps.calcul_id)
        .bind(emetteur)
        .bind(date_execution)
        .bind(total)
        .bind(retenus.len() as i32)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, (b, iban)) in retenus.iter().enumerate() {
            let rang = i as i32 + 1;
            let ligne = Uuid::new_v4();
            let scelle = coffre()
                .sceller(T_LIGNE, "iban_chiffre", ligne, iban)
                .map_err(EntDbError::Domain)?;
            sqlx::query(
                "INSERT INTO ent_paie_virement_ligne (id, etablissement_id, lot_id, bulletin_id, salarie_id, rang, \
                        montant_centimes, iban_chiffre, iban_masque, end_to_end_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(ligne)
            .bind(etab)
            .bind(id)
            .bind(b.id)
            .bind(b.salarie_id)
            .bind(rang)
            .bind(b.net)
            .bind(scelle)
            .bind(b.iban_masque.clone().unwrap_or_else(|| "****".into()))
            .bind(format!("SAL-{annee}{mois:02}-{court}-{rang:04}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(
            &mut tx,
            etab,
            actor,
            "virement_nets_prepare",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        let mut d = detail(&mut tx, etab, actor, id).await?;
        self.masquer_nets(etab, actor, role, &mut d.lignes).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Valide le lot (une autre personne, mot de passe confirmé) et produit le fichier.
    pub async fn paie_lot_nets_valider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
        corps: &ValiderLotNetsBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LotNetsDetailDto, EntDbError> {
        self.exiger_payer(etab, actor, role).await?;
        self.verifier_mot_de_passe_actuel(etab, actor, &corps.mot_de_passe)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let (etat, preparateur) = etat_verrouille(&mut tx, etab, lot).await?;
        if etat != "prepare" {
            return Err(conflit("seul un lot préparé se valide"));
        }
        if crate::individu::meme_individu(&mut tx, etab, preparateur, actor).await? {
            return Err(conflit("la personne qui a préparé le lot ne le valide pas"));
        }
        let (numero, date_execution, emetteur, annee, mois): (String, NaiveDate, Uuid, i32, i32) =
            sqlx::query_as(
                "SELECT l.numero, l.date_execution, l.emetteur_id, k.annee, k.mois FROM ent_paie_virement_lot l \
                   JOIN ent_paie_calcul k ON k.etablissement_id = l.etablissement_id AND k.id = l.calcul_id \
                  WHERE l.etablissement_id = $1 AND l.id = $2",
            )
            .bind(etab)
            .bind(lot)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if date_execution < maintenant.date_naive() {
            return Err(conflit(
                "la date d'exécution est passée : annuler le lot et le refaire",
            ));
        }
        #[derive(sqlx::FromRow)]
        struct Ligne {
            id: Uuid,
            salarie_id: Uuid,
            montant_centimes: i64,
            iban_chiffre: String,
            end_to_end_id: String,
            actuel: Option<String>,
            nom: String,
        }
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT g.id, g.salarie_id, g.montant_centimes, g.iban_chiffre, g.end_to_end_id, s.iban_chiffre AS actuel, \
                    btrim(coalesce(p.prenom, '') || ' ' || p.nom) AS nom \
               FROM ent_paie_virement_ligne g \
               JOIN ent_rh_salarie s ON s.etablissement_id = g.etablissement_id AND s.id = g.salarie_id \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE g.etablissement_id = $1 AND g.lot_id = $2 ORDER BY g.rang",
        )
        .bind(etab)
        .bind(lot)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let c = coffre();
        let mut virements = Vec::with_capacity(lignes.len());
        for l in lignes {
            // Jamais son propre virement : un bénéficiaire ne valide pas le lot qui le paie.
            if crate::paie_rh3b::est_soi_meme(&mut tx, etab, l.salarie_id, actor).await? {
                return Err(conflit(
                    "ce lot contient votre propre salaire : une autre personne le valide",
                ));
            }
            let auteur: Option<Uuid> = sqlx::query_scalar(
                "SELECT demande_par_user_id FROM ent_rh_salarie_iban_demande \
                  WHERE etablissement_id = $1 AND salarie_id = $2 AND etat = 'valide' ORDER BY decide_le DESC LIMIT 1",
            )
            .bind(etab)
            .bind(l.salarie_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(auteur) = auteur {
                if crate::individu::meme_individu(&mut tx, etab, auteur, actor).await? {
                    return Err(conflit(
                        "vous avez saisi un des IBAN payés : une autre personne valide ce lot",
                    ));
                }
            }
            let fige = c
                .ouvrir(T_LIGNE, "iban_chiffre", l.id, &l.iban_chiffre)
                .map_err(EntDbError::Domain)?;
            let actuel = l
                .actuel
                .map(|s| c.ouvrir(T_SALARIE, "iban_chiffre", l.salarie_id, &s))
                .transpose()
                .map_err(EntDbError::Domain)?;
            if actuel.as_deref() != Some(fige.as_str()) {
                return Err(conflit(
                    "l'IBAN d'un salarié a changé depuis la préparation : annuler le lot et le refaire",
                ));
            }
            virements.push(LigneVirement {
                end_to_end_id: l.end_to_end_id,
                montant_centimes: l.montant_centimes,
                nom: l.nom,
                iban: fige,
                bic: None,
                libelle: format!("Salaire {mois:02}/{annee}"),
            });
        }
        let (iban_s, bic_s, tit_s): (String, Option<String>, String) = sqlx::query_as(
            "SELECT iban_chiffre, bic_chiffre, titulaire_chiffre FROM ent_cg_virement_emetteur \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(emetteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let debiteur_iban = c
            .ouvrir(T_EMETTEUR, "iban_chiffre", emetteur, &iban_s)
            .map_err(EntDbError::Domain)?;
        let debiteur_bic = bic_s
            .map(|s| c.ouvrir(T_EMETTEUR, "bic_chiffre", emetteur, &s))
            .transpose()
            .map_err(EntDbError::Domain)?;
        let debiteur_nom = c
            .ouvrir(T_EMETTEUR, "titulaire_chiffre", emetteur, &tit_s)
            .map_err(EntDbError::Domain)?;
        let cree: String = sqlx::query_scalar(
            "SELECT to_char($1::timestamptz AT TIME ZONE 'Europe/Paris', 'YYYY-MM-DD\"T\"HH24:MI:SS')",
        )
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let contenu = generer_pain001(&Pain001 {
            message_id: numero,
            cree_dt_tm: cree,
            initiateur: debiteur_nom.clone(),
            date_execution,
            debiteur_nom,
            debiteur_iban,
            debiteur_bic,
            lignes: virements,
        })
        // Catégorie « salaires » attendue des banques.
        .replace(
            "<SvcLvl><Cd>SEPA</Cd></SvcLvl>",
            "<SvcLvl><Cd>SEPA</Cd></SvcLvl><CtgyPurp><Cd>SALA</Cd></CtgyPurp>",
        );
        let scelle = c
            .sceller(T_LOT, "fichier_chiffre", lot, &contenu)
            .map_err(EntDbError::Domain)?;
        sqlx::query(
            "UPDATE ent_paie_virement_lot SET etat = 'valide', valide_par = $3, valide_le = $4, fichier_chiffre = $5, \
                    fichier_sha256 = $6 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot)
        .bind(actor)
        .bind(maintenant)
        .bind(scelle)
        .bind(sha256_hex(&contenu))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "virement_nets_valide",
            None,
            Some(lot),
            maintenant,
        )
        .await?;
        let mut d = detail(&mut tx, etab, actor, lot).await?;
        self.masquer_nets(etab, actor, role, &mut d.lignes).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Le fichier d'un lot validé, relu à l'identique ; chaque téléchargement est journalisé.
    pub async fn paie_lot_nets_fichier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FichierNetsDto, EntDbError> {
        self.exiger_payer(etab, actor, role).await?;
        // Le fichier porte le net de chacun : réservé à qui établit la paie (R-RH58).
        if !self.paie_voit_impot(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let (etat, _) = etat_verrouille(&mut tx, etab, lot).await?;
        if !matches!(etat.as_str(), "valide" | "remis") {
            return Err(conflit("le fichier n'existe que pour un lot validé"));
        }
        let (numero, scelle, sha): (String, String, String) = sqlx::query_as(
            "SELECT numero, fichier_chiffre, fichier_sha256 FROM ent_paie_virement_lot WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let contenu = coffre()
            .ouvrir(T_LOT, "fichier_chiffre", lot, &scelle)
            .map_err(EntDbError::Domain)?;
        sqlx::query("UPDATE ent_paie_virement_lot SET telecharge_le = COALESCE(telecharge_le, $3) WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lot)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "virement_nets_telecharge",
            None,
            Some(lot),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(FichierNetsDto {
            nom: format!("virement-{numero}.xml"),
            sha256: sha,
            contenu,
        })
    }

    /// Constate que le fichier a été remis à la banque : le lot ne s'annule plus.
    pub async fn paie_lot_nets_remettre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<LotNetsDetailDto, EntDbError> {
        self.exiger_payer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let (etat, _) = etat_verrouille(&mut tx, etab, lot).await?;
        if etat != "valide" {
            return Err(conflit("seul un lot validé se remet"));
        }
        sqlx::query("UPDATE ent_paie_virement_lot SET etat = 'remis', remis_le = $3 WHERE etablissement_id = $1 AND id = $2 AND telecharge_le IS NOT NULL")
            .bind(etab)
            .bind(lot)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mut d = detail(&mut tx, etab, actor, lot).await?;
        self.masquer_nets(etab, actor, role, &mut d.lignes).await?;
        if d.lot.etat != "remis" {
            return Err(conflit("le fichier n'a pas été téléchargé"));
        }
        journaliser(
            &mut tx,
            etab,
            actor,
            "virement_nets_remis",
            None,
            Some(lot),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annule un lot non remis (motif obligatoire) : ses bulletins redeviennent payables.
    pub async fn paie_lot_nets_annuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
        corps: &AnnulerLotNetsBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LotNetsDetailDto, EntDbError> {
        self.exiger_payer(etab, actor, role).await?;
        let motif = corps.motif.trim();
        if !(5..=300).contains(&motif.chars().count()) {
            return Err(refus("motif d'annulation : 5 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let (etat, _) = etat_verrouille(&mut tx, etab, lot).await?;
        if !matches!(etat.as_str(), "prepare" | "valide") {
            return Err(conflit("ce lot ne s'annule plus"));
        }
        let avant = lot_lu(&mut tx, etab, actor, lot).await?;
        if avant.telecharge_le.is_some() && !corps.confirme_non_transmis {
            return Err(conflit(
                "le fichier a été téléchargé : confirmer qu'il n'a pas été transmis à la banque",
            ));
        }
        sqlx::query(
            "UPDATE ent_paie_virement_lot SET etat = 'annule', annule_par = $3, annule_le = $4, annule_motif = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot)
        .bind(actor)
        .bind(maintenant)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_paie_virement_ligne SET actif = false WHERE etablissement_id = $1 AND lot_id = $2")
            .bind(etab)
            .bind(lot)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "virement_nets_annule",
            None,
            Some(lot),
            maintenant,
        )
        .await?;
        let mut d = detail(&mut tx, etab, actor, lot).await?;
        self.masquer_nets(etab, actor, role, &mut d.lignes).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Écriture du paiement (débit du net dû, crédit de la banque), **en brouillard** (`paie.payer` puis `comptabilite.saisir`).
    pub async fn paie_lot_nets_comptabiliser_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<LotNetsDetailDto, EntDbError> {
        self.exiger_payer(etab, actor, role).await?;
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        etat_verrouille(&mut tx, etab, lot).await?;
        let avant = lot_lu(&mut tx, etab, actor, lot).await?;
        if avant.etat != "remis" {
            return Err(conflit("l'écriture de paiement suit la remise à la banque"));
        }
        if avant.ecriture_id.is_some() {
            return Err(conflit("l'écriture de ce lot existe déjà"));
        }
        let choisi: Option<String> = sqlx::query_scalar(
            "SELECT compte_numero FROM ent_paie_compte_schema WHERE etablissement_id = $1 AND role = 'dette_net'",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let compte_net = choisi.unwrap_or_else(|| {
            paie::ecritures::ROLES
                .iter()
                .find(|r| r.0 == "dette_net")
                .map(|r| r.1.to_string())
                .unwrap_or_default()
        });
        let entite = entite_id(&mut tx, etab).await?;
        let tiers =
            crate::paie_rh19c::tiers_agrege(&mut tx, etab, entite, &compte_net, maintenant).await?;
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
            date_ecriture: avant.date_execution,
            date_piece: Some(avant.date_execution),
            piece_ref: Some(avant.numero.clone()),
            libelle: format!("Virement des salaires {:02}/{}", avant.mois, avant.annee),
            lignes: vec![
                ligne(&compte_net, tiers, avant.total_centimes, 0),
                ligne("512000", None, 0, avant.total_centimes),
            ],
        };
        let e = self
            .cg_saisir_od_tx(&mut tx, etab, actor, &corps, maintenant)
            .await?;
        sqlx::query("UPDATE ent_paie_virement_lot SET ecriture_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lot)
            .bind(e.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "virement_nets_comptabilise",
            None,
            Some(lot),
            maintenant,
        )
        .await?;
        let mut d = detail(&mut tx, etab, actor, lot).await?;
        self.masquer_nets(etab, actor, role, &mut d.lignes).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ───────────────────────── IBAN demandé par le salarié ─────────────────────────

    /// « Mon IBAN » : masques seulement, une entrée par fiche de salarié de ce compte. Aucun droit requis.
    pub async fn rh_mes_ibans_a(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<MonIbanDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT s.id, e.raison_sociale, s.iban_masque, \
                    (SELECT d.iban_masque FROM ent_rh_salarie_iban_demande d WHERE d.etablissement_id = s.etablissement_id \
                        AND d.salarie_id = s.id AND d.etat = 'en_attente' LIMIT 1), \
                    (SELECT CASE WHEN d.etat = 'refuse' THEN d.refus_motif END FROM ent_rh_salarie_iban_demande d \
                        WHERE d.etablissement_id = s.etablissement_id AND d.salarie_id = s.id AND d.etat <> 'remplace' \
                        ORDER BY d.demande_le DESC LIMIT 1) \
               FROM ent_rh_salarie s \
               JOIN ent_rh_employeur e ON e.etablissement_id = s.etablissement_id AND e.id = s.employeur_id \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE s.etablissement_id = $1 AND p.user_id = $2 ORDER BY s.cree_le",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(salarie_id, employeur, iban_masque, en_attente_masque, dernier_refus)| {
                    MonIbanDto {
                        salarie_id,
                        employeur,
                        iban_masque,
                        en_attente_masque,
                        dernier_refus,
                    }
                },
            )
            .collect())
    }

    /// Le salarié demande un nouvel IBAN pour **sa** fiche, mot de passe confirmé ; une autre personne le valide.
    pub async fn rh_demander_mon_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        salarie: Uuid,
        corps: &DemanderMonIbanBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let la_mienne = crate::paie_rh3b::est_ma_fiche(&mut tx, etab, salarie, actor).await?;
        tx.commit().await.map_err(db)?;
        if !la_mienne {
            return Err(introuvable());
        }
        self.verifier_mot_de_passe_actuel(etab, actor, &corps.mot_de_passe)
            .await?;
        let saisie = DemanderIbanBody {
            iban: corps.iban.clone(),
        };
        self.rh_enregistrer_demande_iban(etab, actor, salarie, &saisie, maintenant)
            .await?;
        Ok(())
    }

    /// Demandes à décider, nommées (`paie.iban.valider`).
    pub async fn rh_ibans_a_valider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<IbanAValiderDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieIbanValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, Option<String>, DateTime<Utc>, bool)> = sqlx::query_as(
            "SELECT d.id, d.salarie_id, btrim(coalesce(p.prenom, '') || ' ' || p.nom), d.iban_masque, s.iban_masque, \
                    d.demande_le, COALESCE(p.user_id = d.demande_par_user_id, false) \
               FROM ent_rh_salarie_iban_demande d \
               JOIN ent_rh_salarie s ON s.etablissement_id = d.etablissement_id AND s.id = d.salarie_id \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE d.etablissement_id = $1 AND d.etat = 'en_attente' ORDER BY d.demande_le, d.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    salarie_id,
                    salarie_nom,
                    iban_masque,
                    iban_actuel_masque,
                    demande_le,
                    par_le_salarie,
                )| {
                    IbanAValiderDto {
                        id,
                        salarie_id,
                        salarie_nom,
                        iban_masque,
                        iban_actuel_masque,
                        demande_le,
                        par_le_salarie,
                    }
                },
            )
            .collect())
    }

    /// L'IBAN demandé, en clair, pour le comparer au relevé d'identité bancaire ; journalisé.
    pub async fn rh_lire_iban_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        demande: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<String, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieIbanValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT salarie_id, iban_chiffre FROM ent_rh_salarie_iban_demande \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_attente'",
        )
        .bind(etab)
        .bind(demande)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (salarie, scelle) = l.ok_or_else(introuvable)?;
        let clair = coffre()
            .ouvrir(T_DEMANDE, "iban_chiffre", demande, &scelle)
            .map_err(EntDbError::Domain)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "iban_lu",
            Some(salarie),
            Some(demande),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(clair)
    }
}
