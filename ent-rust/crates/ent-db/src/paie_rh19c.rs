//! Socle 49 (paie), lot RH19c : écritures comptables de la paie, transmises au socle 48 **en brouillard seulement**
//! (`docs/socles/49_PAIE.md` ; R-CG1, R-RH53).
//!
//! * **Schéma des comptes** : un compte par rôle (rémunérations 641, cotisations 645, dettes 421, 431, 437, prélèvement à la source,
//!   provision de congés payés…), valeurs par défaut du schéma usuel, modifiables par établissement. **À CONFIRMER par
//!   l'expert-comptable.**
//! * **Aperçu** puis **transmission** de l'écriture d'un journal de paie (calcul validé) ou d'une provision de congés payés (variation
//!   depuis la précédente) : jamais validée ici, une seule transmission par objet, refusée si l'écriture est déséquilibrée ou si un
//!   compte manque au plan de l'entité.

use crate::comptabilite::entite_id;
use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh13a::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_paie as paie;
use ent_types::comptabilite::{LigneOdBody, SaisirOdBody};
use ent_types::paie_rh19c::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

async fn comptes_etab(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<BTreeMap<String, String>, EntDbError> {
    let l: Vec<(String, String)> = sqlx::query_as(
        "SELECT role, compte_numero FROM ent_paie_compte_schema WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().collect())
}

fn compte_de<'a>(choix: &'a BTreeMap<String, String>) -> impl Fn(&str) -> String + 'a {
    move |role: &str| {
        choix.get(role).cloned().unwrap_or_else(|| {
            paie::ecritures::ROLES
                .iter()
                .find(|r| r.0 == role)
                .map(|r| r.1.to_string())
                .unwrap_or_default()
        })
    }
}

/// Aperçu (lignes, écart, comptes manquants) de lignes d'écriture ; l'entité comptable peut ne pas exister (alors tout manque).
/// R-RH58 : retire de la réponse les lignes du net à payer et du prélèvement à la source, et l'écart qui les donnerait.
/// L'écriture transmise reste entière.
fn masquer_impot(mut d: EcriturePaieDto) -> EcriturePaieDto {
    d.lignes.retain(|l| {
        l.libelle != paie::ecritures::LIBELLE_NET && l.libelle != paie::ecritures::LIBELLE_PAS
    });
    d.ecart_centimes = 0;
    d
}

async fn apercu(
    conn: &mut PgConnection,
    etab: Uuid,
    lignes: Vec<paie::ecritures::LigneEcriture>,
    ecart: i64,
    ecriture_id: Option<Uuid>,
) -> Result<EcriturePaieDto, EntDbError> {
    let entite = entite_id(conn, etab).await.ok();
    let mut manquants: Vec<String> = Vec::new();
    for l in &lignes {
        let existe: bool = match entite {
            Some(e) => sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif)",
            )
            .bind(etab)
            .bind(e)
            .bind(&l.compte)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?,
            None => false,
        };
        if !existe && !manquants.contains(&l.compte) {
            manquants.push(l.compte.clone());
        }
    }
    Ok(EcriturePaieDto {
        lignes: lignes
            .into_iter()
            .map(|l| LigneEcriturePaieDto {
                compte_numero: l.compte,
                libelle: l.libelle,
                debit_centimes: l.debit_centimes,
                credit_centimes: l.credit_centimes,
            })
            .collect(),
        ecart_centimes: ecart,
        comptes_manquants: manquants,
        ecriture_id,
    })
}

async fn deja_transmise(
    conn: &mut PgConnection,
    etab: Uuid,
    objet: &str,
    objet_id: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT ecriture_id FROM ent_paie_ecriture_transmise WHERE etablissement_id = $1 AND objet = $2 AND objet_id = $3",
    )
    .bind(etab)
    .bind(objet)
    .bind(objet_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

/// Tiers « personnel » agrégé d'un compte collectif (421, 425…) : l'écriture de paie est globale, sans ventilation par salarié
/// (R-RH41) ; une ligne sur un compte collectif porte pourtant un tiers du même compte (socle 48). Réutilise le premier tiers
/// « personnel » du compte, sinon en crée un. `None` pour un compte qui n'est pas collectif.
pub(crate) async fn tiers_agrege(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    compte_numero: &str,
    maintenant: DateTime<Utc>,
) -> Result<Option<Uuid>, EntDbError> {
    let (compte, _, nature) =
        crate::comptabilite::compte_par_numero(conn, etab, entite, compte_numero).await?;
    if nature != "tiers_collectif" {
        return Ok(None);
    }
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_cg_tiers WHERE etablissement_id = $1 AND entite_id = $2 AND type = 'personnel' \
         AND compte_collectif_id = $3 ORDER BY numero LIMIT 1",
    )
    .bind(etab)
    .bind(entite)
    .bind(compte)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(id) = existant {
        return Ok(Some(id));
    }
    let n = crate::comptabilite::compteur_suivant(conn, etab, entite, "tiers:S").await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_tiers (id, etablissement_id, entite_id, numero, type, compte_collectif_id, fin_compte_id, cree_le) \
         VALUES ($1, $2, $3, $4, 'personnel', $5, NULL, $6)",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(format!("S{n:06}"))
    .bind(compte)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Some(id))
}

/// Lignes de l'écriture du journal d'un calcul validé : (lignes, écart, date de l'écriture, pièce, libellé).
type Preparee = (
    Vec<paie::ecritures::LigneEcriture>,
    i64,
    NaiveDate,
    String,
    String,
);

/// Une provision dont l'écriture est transmise : (id, date, calculée le, indemnités, charges).
type Transmise = (Uuid, NaiveDate, DateTime<Utc>, i64, i64);

/// La plus récente des AUTRES provisions transmises du même employeur ; avec `avant`, seulement parmi celles qui la précèdent.
async fn derniere_provision_transmise(
    conn: &mut PgConnection,
    etab: Uuid,
    provision: Uuid,
    avant: Option<(NaiveDate, DateTime<Utc>)>,
) -> Result<Option<Transmise>, EntDbError> {
    sqlx::query_as(
        "SELECT p.id, p.au, p.calcule_le, p.indemnites_centimes, p.charges_centimes FROM ent_paie_provision_cp p \
           JOIN ent_paie_ecriture_transmise t ON t.etablissement_id = p.etablissement_id AND t.objet = 'provision_cp' \
                AND t.objet_id = p.id \
          WHERE p.etablissement_id = $1 AND p.id <> $2 AND p.employeur_id = (SELECT employeur_id FROM ent_paie_provision_cp \
                    WHERE etablissement_id = $1 AND id = $2) \
            AND ($3::date IS NULL OR (p.au, p.calcule_le) < ($3::date, $4::timestamptz)) \
          ORDER BY p.au DESC, p.calcule_le DESC, p.id LIMIT 1",
    )
    .bind(etab)
    .bind(provision)
    .bind(avant.map(|a| a.0))
    .bind(avant.map(|a| a.1))
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Le schéma des comptes de la paie (`paie.bulletins.lire`) : un compte par rôle, défaut ou choix de l'établissement.
    pub async fn paie_schema_comptable_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CompteSchemaDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let choix = comptes_etab(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(paie::ecritures::ROLES
            .iter()
            .map(|(r, defaut, libelle)| CompteSchemaDto {
                role: (*r).to_string(),
                libelle: (*libelle).to_string(),
                compte_numero: choix
                    .get(*r)
                    .cloned()
                    .unwrap_or_else(|| (*defaut).to_string()),
                par_defaut: !choix.contains_key(*r),
            })
            .collect())
    }

    /// Choisit le compte d'un rôle (`comptabilite.parametrer`) ; journalisé.
    pub async fn paie_definir_compte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        role_schema: &str,
        b: &DefinirCompteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteSchemaDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let Some((_, _, libelle)) = paie::ecritures::ROLES.iter().find(|r| r.0 == role_schema)
        else {
            return Err(refus("rôle de compte inconnu du schéma de paie"));
        };
        let numero = b.compte_numero.trim();
        if !(3..=10).contains(&numero.len()) || !numero.chars().all(|c| c.is_ascii_digit()) {
            return Err(refus("numéro de compte invalide (3 à 10 chiffres)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_paie_compte_schema (id, etablissement_id, role, compte_numero, modifie_par, modifie_le) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (etablissement_id, role) DO UPDATE SET compte_numero = EXCLUDED.compte_numero, \
                 modifie_par = EXCLUDED.modifie_par, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(role_schema)
        .bind(numero)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "schema_comptable_defini",
            None,
            None,
            Some(role_schema),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(CompteSchemaDto {
            role: role_schema.to_string(),
            libelle: (*libelle).to_string(),
            compte_numero: numero.to_string(),
            par_defaut: false,
        })
    }

    async fn preparer_journal(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul: Uuid,
    ) -> Result<Preparee, EntDbError> {
        // L'écriture se calcule sur le journal entier, sinon elle serait déséquilibrée pour qui ne voit pas l'impôt ; les
        // réponses sont masquées par l'appelant (`masquer_impot`).
        self.paie_exiger_montants(etab, actor, role).await?;
        let j = self.paie_journal_complet(etab, calcul).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let choix = comptes_etab(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        let source: Vec<paie::ecritures::LigneJournal<'_>> = j
            .lignes
            .iter()
            .map(|l| {
                (
                    l.rubrique.as_str(),
                    l.nature.as_str(),
                    l.montant_sal_centimes,
                    l.montant_pat_centimes,
                )
            })
            .collect();
        let f = compte_de(&choix);
        let mois = u32::try_from(j.mois).map_err(|_| refus("mois invalide"))?;
        let (_, fin) = crate::paie_rh12::bornes_mois(j.annee, mois)?;
        // Le moteur porte la part retraite sur sa propre rubrique : la reporter une seconde fois fausserait les deux dettes.
        // Seul un bulletin d'avant cette rubrique (réduction d'un seul tenant) se ventile ici.
        let deja_ventilee = j
            .lignes
            .iter()
            .any(|l| l.rubrique == paie::catalogue::RGDU_RETRAITE);
        let reduction: i64 = if deja_ventilee {
            0
        } else {
            -j.lignes
                .iter()
                .filter(|l| l.rubrique == paie::catalogue::RGDU)
                .map(|l| l.montant_pat_centimes)
                .sum::<i64>()
        };
        let part_retraite = self
            .part_retraite_reduction_a_date(etab, calcul, reduction, fin)
            .await?;
        let (lignes, ecart) = paie::ecritures::ecriture_paie(
            &source,
            j.net_a_payer_centimes,
            j.pas_centimes,
            part_retraite,
            &f,
        );
        Ok((
            lignes,
            ecart,
            fin,
            format!(
                "PAIE-{}-{:02}-{}",
                j.annee,
                j.mois,
                &calcul.to_string()[..8]
            ),
            format!("Paie {:02}/{}", j.mois, j.annee),
        ))
    }

    /// Part de la réduction générale d'un calcul qui revient à la retraite complémentaire : taux patronaux de tranche 1 lus aux
    /// bulletins, coefficient maximal (Tmin + Tdelta selon le FNAL appliqué) lu au référentiel à la date de l'écriture. Sans ces
    /// valeurs, tout reste sur l'URSSAF.
    async fn part_retraite_reduction_a_date(
        &self,
        etab: Uuid,
        calcul: Uuid,
        reduction: i64,
        date: NaiveDate,
    ) -> Result<i64, EntDbError> {
        if reduction <= 0 {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let taux: Vec<(String, i64)> = sqlx::query_as(
            "SELECT l.rubrique, COALESCE(max(l.taux_pat_pm), 0)::BIGINT FROM ent_paie_bulletin_ligne l JOIN ent_paie_bulletin b \
                 ON b.etablissement_id = l.etablissement_id AND b.id = l.bulletin_id \
              WHERE b.etablissement_id = $1 AND b.calcul_id = $2 AND l.rubrique IN ($3, $4, $5) GROUP BY l.rubrique",
        )
        .bind(etab)
        .bind(calcul)
        .bind(paie::catalogue::RETRAITE_T1)
        .bind(paie::catalogue::CEG_T1)
        .bind(paie::catalogue::FNAL)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let retraite: i64 = taux
            .iter()
            .filter(|t| t.0 != paie::catalogue::FNAL)
            .map(|t| t.1)
            .sum();
        let fnal = taux
            .iter()
            .find(|t| t.0 == paie::catalogue::FNAL)
            .map_or(0, |t| t.1);
        let mut valeurs = [0i64; 4];
        for (i, code) in [
            "rgdu_tmin",
            "rgdu_tdelta_moins_50",
            "rgdu_tdelta_50_et_plus",
            "taux_fnal_50_et_plus",
        ]
        .into_iter()
        .enumerate()
        {
            let Some(p) = self.paie_parametre_a_date(code, "", None, date).await? else {
                return Ok(0);
            };
            valeurs[i] = p.valeur;
        }
        let [tmin, moins, plus, fnal_50] = valeurs;
        let total = tmin + if fnal >= fnal_50 { plus } else { moins };
        Ok(paie::ecritures::part_retraite_reduction(
            reduction, retraite, total,
        ))
    }

    /// Aperçu de l'écriture d'un journal de paie (`paie.calculer` ou `paie.valider`) : lignes, écart, comptes manquants, transmission.
    pub async fn paie_ecriture_journal_apercu_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul: Uuid,
    ) -> Result<EcriturePaieDto, EntDbError> {
        let (lignes, ecart, _, _, _) = self.preparer_journal(etab, actor, role, calcul).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let t = deja_transmise(&mut tx, etab, "journal", calcul).await?;
        let d = apercu(&mut tx, etab, lignes, ecart, t).await?;
        tx.commit().await.map_err(db)?;
        if self.paie_voit_impot(etab, actor, role).await? {
            Ok(d)
        } else {
            Ok(masquer_impot(d))
        }
    }

    /// Transmet l'écriture du journal d'un calcul validé à la comptabilité, **en brouillard** (`paie.valider`, puis
    /// `comptabilite.saisir` côté comptabilité). Une seule fois ; refusée si déséquilibrée ou si un compte manque.
    pub async fn paie_ecriture_journal_transmettre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EcriturePaieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieValider)
            .await?;
        let (lignes, ecart, date, piece, libelle) =
            self.preparer_journal(etab, actor, role, calcul).await?;
        let voit_impot = self.paie_voit_impot(etab, actor, role).await?;
        let d = self
            .transmettre(
                etab, actor, role, "journal", calcul, None, lignes, ecart, date, piece, libelle,
                maintenant,
            )
            .await?;
        Ok(if voit_impot { d } else { masquer_impot(d) })
    }

    #[allow(clippy::too_many_arguments)]
    async fn transmettre(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        objet: &str,
        objet_id: Uuid,
        // Provision seulement : la précédente transmise sur laquelle la variation a été calculée.
        precedente_attendue: Option<Option<Uuid>>,
        lignes: Vec<paie::ecritures::LigneEcriture>,
        ecart: i64,
        date: NaiveDate,
        piece: String,
        libelle: String,
        maintenant: DateTime<Utc>,
    ) -> Result<EcriturePaieDto, EntDbError> {
        // Droit côté comptabilité vérifié ici : le corps de la saisie s'exécute dans NOTRE transaction (R-CG1).
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        // Une seule transaction : brouillard + marqueur de transmission + geste sont validés ensemble ou pas du tout
        // (aucun brouillard orphelin, aucune double transmission, même en cas de panne ou de rejeu).
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrou de transmission par objet : sérialise deux transmissions simultanées du même élément.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("paie19c:{etab}:{objet}:{objet_id}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if deja_transmise(&mut tx, etab, objet, objet_id)
            .await?
            .is_some()
        {
            return Err(conflit("l'écriture de cet élément est déjà transmise"));
        }
        if let Some(attendue) = precedente_attendue {
            // Deux provisions différentes ne se transmettent pas en même temps sur la même base.
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(format!("paie19c-provision:{etab}"))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let actuelle = derniere_provision_transmise(&mut tx, etab, objet_id, None)
                .await?
                .map(|p| p.0);
            if actuelle != attendue {
                return Err(conflit(
                    "une autre provision a été transmise entre-temps : revoir l'aperçu",
                ));
            }
        }
        let d = apercu(&mut tx, etab, lignes, ecart, None).await?;
        if d.lignes.is_empty() {
            return Err(conflit("aucune écriture à transmettre (montants nuls)"));
        }
        if d.ecart_centimes != 0 {
            return Err(conflit(
                "écriture déséquilibrée : le schéma des comptes ou le journal est à revoir avec l'expert-comptable",
            ));
        }
        if !d.comptes_manquants.is_empty() {
            return Err(conflit(
                "comptes du schéma absents du plan de l'entité comptable : à créer ou à remplacer dans le schéma",
            ));
        }
        let entite = entite_id(&mut tx, etab).await?;
        let mut tiers_par_compte: BTreeMap<String, Option<Uuid>> = BTreeMap::new();
        let mut lignes_od: Vec<LigneOdBody> = Vec::with_capacity(d.lignes.len());
        for l in &d.lignes {
            if !tiers_par_compte.contains_key(&l.compte_numero) {
                let t = tiers_agrege(&mut tx, etab, entite, &l.compte_numero, maintenant).await?;
                tiers_par_compte.insert(l.compte_numero.clone(), t);
            }
            lignes_od.push(LigneOdBody {
                compte_numero: l.compte_numero.clone(),
                section_activite_id: None,
                tiers_id: tiers_par_compte[&l.compte_numero],
                libelle: Some(l.libelle.clone()),
                debit_centimes: l.debit_centimes,
                credit_centimes: l.credit_centimes,
                echeance: None,
            });
        }
        let body = SaisirOdBody {
            journal_code: None,
            date_ecriture: date,
            date_piece: Some(date),
            piece_ref: Some(piece),
            libelle,
            lignes: lignes_od,
        };
        let e = self
            .cg_saisir_od_tx(&mut tx, etab, actor, &body, maintenant)
            .await?;
        sqlx::query(
            "INSERT INTO ent_paie_ecriture_transmise (id, etablissement_id, objet, objet_id, ecriture_id, transmise_par, transmise_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(objet)
        .bind(objet_id)
        .bind(e.id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "ecriture_paie_transmise",
            None,
            Some(objet_id),
            Some(objet),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(EcriturePaieDto {
            ecriture_id: Some(e.id),
            ..d
        })
    }

    async fn preparer_provision(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        provision: Uuid,
    ) -> Result<(Preparee, Option<Uuid>), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<(NaiveDate, i64, i64, DateTime<Utc>)> = sqlx::query_as(
            "SELECT au, indemnites_centimes, charges_centimes, calcule_le FROM ent_paie_provision_cp \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(provision)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (au, indemnites, charges, calcule_le) = p.ok_or_else(introuvable)?;
        // La variation se calcule contre la dernière provision TRANSMISE, jamais contre un calcul resté sans écriture.
        let precedente = if deja_transmise(&mut tx, etab, "provision_cp", provision)
            .await?
            .is_some()
        {
            derniere_provision_transmise(&mut tx, etab, provision, Some((au, calcule_le))).await?
        } else {
            let derniere = derniere_provision_transmise(&mut tx, etab, provision, None).await?;
            if derniere.is_some_and(|d| (d.1, d.2) > (au, calcule_le)) {
                return Err(conflit(
                    "une provision plus récente est déjà transmise : celle-ci est antérieure et ne se transmet plus",
                ));
            }
            derniere
        };
        let choix = comptes_etab(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        let (base, pi, pc) = precedente.map_or((None, 0, 0), |p| (Some(p.0), p.3, p.4));
        let f = compte_de(&choix);
        let lignes = paie::ecritures::ecriture_provision(indemnites, charges, pi, pc, &f);
        Ok((
            (
                lignes,
                0,
                au,
                format!("PROV-CP-{}-{}", au, &provision.to_string()[..8]),
                format!("Provision de congés payés au {}", au.format("%d/%m/%Y")),
            ),
            base,
        ))
    }

    /// Aperçu de l'écriture de variation d'une provision de congés payés (`paie.bulletins.lire`).
    pub async fn paie_ecriture_provision_apercu_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        provision: Uuid,
    ) -> Result<EcriturePaieDto, EntDbError> {
        let ((lignes, ecart, _, _, _), _) = self
            .preparer_provision(etab, actor, role, provision)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let t = deja_transmise(&mut tx, etab, "provision_cp", provision).await?;
        let d = apercu(&mut tx, etab, lignes, ecart, t).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Transmet en brouillard l'écriture de variation d'une provision (`paie.valider`, puis `comptabilite.saisir`).
    pub async fn paie_ecriture_provision_transmettre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        provision: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EcriturePaieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieValider)
            .await?;
        let ((lignes, ecart, date, piece, libelle), base) = self
            .preparer_provision(etab, actor, role, provision)
            .await?;
        self.transmettre(
            etab,
            actor,
            role,
            "provision_cp",
            provision,
            Some(base),
            lignes,
            ecart,
            date,
            piece,
            libelle,
            maintenant,
        )
        .await
    }
}
