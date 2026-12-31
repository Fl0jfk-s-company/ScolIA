//! Socle 48 (comptabilité), lot CG10 : **immobilisations linéaires, subventions, fonds dédiés** (`§15`, `§36`, migration 2974).
//!
//! * **bien en valeur** : coût, mise en service, durée linéaire (ou bien non amorti), comptes d'immobilisation et d'amortissement
//!   fixés par la catégorie dans le plan livré ; numéro `I000001` ; une fois une dotation proposée, le plan est figé (garde de base) ;
//! * **plan d'amortissement** : dotation de chaque exercice en jours sur 360 (30/360), par **cumul arrondi** : la somme des dotations
//!   égale exactement le coût, sans dérive d'arrondi ; un bien sorti s'arrête à la date de sortie (exclue) ;
//! * **dotations proposées** : une écriture en **brouillard** par bien et par exercice, née du schéma `dotation_amortissement` par
//!   le moteur (R-CG1, idempotente) ; la ligne 681100 est répartie sur la section d'activité du bien (« administration » par
//!   défaut) pour pouvoir être validée ; la validation reste au comptable ;
//! * **subventions** : fonctionnement ou investissement, reçues par fractions ; une réception d'investissement passe par le schéma
//!   `subvention_investissement_recue` (512 / 131) ; la **quote-part** virée au résultat suit l'amortissement des biens financés
//!   (schéma `quote_part_subvention`, 139 / 777), par cumul arrondi, proposée avec les dotations ;
//! * **fonds dédiés** d'une subvention de fonctionnement : report de la clôture d'un exercice, repris (emploi) sur le suivant.
//!
//! Droits : `immobilisations.lire` et `immobilisations.gerer` (§23.1), sans rôle par défaut (D-017). Chaque geste est journalisé.
//!
//! Hors de ce lot : écriture de **sortie** (cession, rebut) — le plan livré n'a ni 675 ni 775 et l'avis du cabinet est requis —,
//! écritures des fonds dédiés (689, 194, 789), mode dégressif, composants et dépréciations (Q-CG32), reprise des amortissements
//! antérieurs à ScolIA (CG18), inventaire en valeur contre inventaire physique du 44 (CGA-249).

use crate::comptabilite::{compteur_suivant, contrepasser_une, entite_id, geste};
use crate::comptabilite_analytique::{poser_part, semer_axes};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Comptes (bien, amortissement) de chaque catégorie, dans le plan ANC livré.
pub(crate) fn comptes_categorie(categorie: &str) -> Option<(&'static str, &'static str)> {
    match categorie {
        "logiciel" => Some(("205000", "280500")),
        "construction" => Some(("213000", "281300")),
        "materiel" => Some(("215000", "281500")),
        "informatique" => Some(("218300", "281830")),
        "mobilier" => Some(("218400", "281840")),
        _ => None,
    }
}

/// Nombre de jours entre deux dates sur la base 30/360 (jour borné à 30).
pub(crate) fn jours_360(a: NaiveDate, b: NaiveDate) -> i64 {
    let (da, db_) = (i64::from(a.day().min(30)), i64::from(b.day().min(30)));
    (i64::from(b.year()) - i64::from(a.year())) * 360
        + (i64::from(b.month()) - i64::from(a.month())) * 30
        + (db_ - da)
}

/// Amortissement cumulé d'un bien linéaire au début du jour `jusqu_a` (exclu), arrondi au centime le plus proche.
pub(crate) fn cumul_amorti(
    cout: i64,
    duree_mois: i32,
    mise_en_service: NaiveDate,
    jusqu_a: NaiveDate,
) -> i64 {
    let total = i128::from(duree_mois) * 30;
    if total <= 0 {
        return 0;
    }
    let ecoules = i128::from(jours_360(mise_en_service, jusqu_a).clamp(0, total as i64));
    ((i128::from(cout) * ecoules * 2 + total) / (total * 2)) as i64
}

/// Base, durée et départ du calcul : un bien repris amortit sa valeur restante sur sa durée restante, à partir de la reprise.
pub(crate) fn base_amortissement(
    cout: i64,
    duree_mois: Option<i32>,
    mise_en_service: NaiveDate,
    cumul_repris: i64,
    reprise_le: Option<NaiveDate>,
    duree_restante: Option<i32>,
) -> (i64, Option<i32>, NaiveDate) {
    match reprise_le {
        Some(r) => (cout - cumul_repris, duree_restante, r),
        None => (cout, duree_mois, mise_en_service),
    }
}

/// Dotation d'un exercice `[du, au]` : cumul à la fin de l'exercice moins cumul au début, borné par la date de sortie.
pub(crate) fn dotation_exercice(
    cout: i64,
    duree_mois: Option<i32>,
    mise_en_service: NaiveDate,
    sortie: Option<NaiveDate>,
    du: NaiveDate,
    au: NaiveDate,
) -> i64 {
    let Some(duree) = duree_mois else { return 0 };
    let fin = au + Duration::days(1);
    let fin = sortie.map_or(fin, |s| s.min(fin));
    let debut = sortie.map_or(du, |s| s.min(du));
    (cumul_amorti(cout, duree, mise_en_service, fin)
        - cumul_amorti(cout, duree, mise_en_service, debut))
    .max(0)
}

#[derive(sqlx::FromRow)]
struct Brute {
    id: Uuid,
    numero: String,
    libelle: String,
    categorie: String,
    compte_immobilisation: String,
    compte_amortissement: String,
    mise_en_service: NaiveDate,
    cout_centimes: i64,
    mode: String,
    duree_mois: Option<i32>,
    section_id: Option<Uuid>,
    facture_ref: Option<String>,
    bien_id: Option<Uuid>,
    subvention_id: Option<Uuid>,
    amorti: i64,
    sortie_le: Option<NaiveDate>,
    sortie_motif: Option<String>,
    prix_cession_centimes: Option<i64>,
}

const COLONNES_IMMO: &str = "i.id, i.numero, i.libelle, i.categorie, ci.numero AS compte_immobilisation, \
     ca.numero AS compte_amortissement, i.mise_en_service, i.cout_centimes, i.mode, \
     i.duree_mois, i.section_id, i.facture_ref, i.bien_id, i.subvention_id, \
     COALESCE((SELECT sum(a.dotation_centimes) FROM ent_cg_amortissement a \
                WHERE a.etablissement_id = i.etablissement_id AND a.immobilisation_id = i.id AND a.annule_le IS NULL), 0)::BIGINT + i.cumul_repris_centimes AS amorti, \
     i.sortie_le, i.sortie_motif, i.prix_cession_centimes";

const JOINTURES_IMMO: &str = "FROM ent_cg_immobilisation i \
     JOIN ent_cg_compte ci ON ci.etablissement_id = i.etablissement_id AND ci.id = i.compte_immobilisation_id \
     JOIN ent_cg_compte ca ON ca.etablissement_id = i.etablissement_id AND ca.id = i.compte_amortissement_id";

fn vers_dto(r: Brute) -> ImmobilisationDto {
    ImmobilisationDto {
        id: r.id,
        numero: r.numero,
        libelle: r.libelle,
        categorie: r.categorie,
        compte_immobilisation: r.compte_immobilisation,
        compte_amortissement: r.compte_amortissement,
        mise_en_service: r.mise_en_service,
        cout_centimes: r.cout_centimes,
        mode: r.mode,
        duree_mois: r.duree_mois,
        section_id: r.section_id,
        facture_ref: r.facture_ref,
        bien_id: r.bien_id,
        subvention_id: r.subvention_id,
        amorti_propose_centimes: r.amorti,
        valeur_nette_centimes: r.cout_centimes - r.amorti,
        sortie_le: r.sortie_le,
        sortie_motif: r.sortie_motif,
        prix_cession_centimes: r.prix_cession_centimes,
    }
}

async fn immobilisation_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ImmobilisationDto, EntDbError> {
    let r: Option<Brute> = sqlx::query_as(&format!(
        "SELECT {COLONNES_IMMO} {JOINTURES_IMMO} WHERE i.etablissement_id = $1 AND i.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(vers_dto)
        .ok_or_else(|| refus("immobilisation inconnue"))
}

/// Prépare l'annulation d'une écriture de dotation : rend `true` si elle est en brouillard (à supprimer une fois détachée), et
/// contrepasse une écriture validée qui ne l'est pas déjà. La contrepassation reste dans l'exercice de la dotation (datée de sa
/// fin) : ailleurs, les deux exercices seraient faux.
async fn defaire_ecriture(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    ecriture: Uuid,
    peut_valider: bool,
    motif: &str,
    fin_exercice: NaiveDate,
    maintenant: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    let (etat, deja): (String, bool) = sqlx::query_as(
        "SELECT e.etat, EXISTS (SELECT 1 FROM ent_cg_ecriture c WHERE c.etablissement_id = e.etablissement_id \
                                  AND c.contrepasse_ecriture_id = e.id) \
           FROM ent_cg_ecriture e WHERE e.etablissement_id = $1 AND e.id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(ecriture)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if etat == "brouillard" {
        return Ok(true);
    }
    if !deja {
        if !peut_valider {
            return Err(EntDbError::Forbidden);
        }
        let inverse = contrepasser_une(
            conn,
            etab,
            actor,
            ecriture,
            Some(fin_exercice),
            motif,
            maintenant,
        )
        .await?;
        let meme_exercice: bool = sqlx::query_scalar(
            "SELECT a.exercice_id = b.exercice_id FROM ent_cg_ecriture a, ent_cg_ecriture b \
              WHERE a.etablissement_id = $1 AND b.etablissement_id = $1 AND a.id = $2 AND b.id = $3",
        )
        .bind(etab)
        .bind(ecriture)
        .bind(inverse)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !meme_exercice {
            return Err(conflit(
                "la dernière période de l'exercice est close : la dotation ne s'annule plus",
            ));
        }
    }
    Ok(false)
}

async fn supprimer_brouillard(
    conn: &mut PgConnection,
    etab: Uuid,
    ecriture: Uuid,
) -> Result<(), EntDbError> {
    for requete in [
        "DELETE FROM ent_cg_ecriture_analytique a USING ent_cg_ecriture_ligne l \
          WHERE a.etablissement_id = $1 AND l.etablissement_id = $1 AND a.ligne_id = l.id AND l.ecriture_id = $2",
        "DELETE FROM ent_cg_ecriture_ligne WHERE etablissement_id = $1 AND ecriture_id = $2",
        "DELETE FROM ent_cg_ecriture WHERE etablissement_id = $1 AND id = $2",
    ] {
        sqlx::query(requete).bind(etab).bind(ecriture).execute(&mut *conn).await.map_err(db)?;
    }
    Ok(())
}

async fn section_par_defaut(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    for essai in 0..2 {
        let s: Option<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_cg_section s JOIN ent_cg_axe a ON a.etablissement_id = s.etablissement_id AND a.id = s.axe_id \
              WHERE s.etablissement_id = $1 AND s.entite_id = $2 AND a.code = 'activite' AND s.code = 'administration' AND s.actif",
        )
        .bind(etab)
        .bind(entite)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some(s) = s {
            return Ok(s);
        }
        if essai == 0 {
            semer_axes(conn, etab, entite, maintenant).await?;
        }
    }
    Err(conflit(
        "section « administration » inactive : en choisir une pour le bien",
    ))
}

/// Répartit à 100 % la ligne de `compte` d'une écriture sur une section d'activité (sans quoi elle ne se valide pas).
async fn repartir_ligne(
    conn: &mut PgConnection,
    etab: Uuid,
    ecriture: &EcritureDto,
    compte: &str,
    section: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let l = ecriture
        .lignes
        .iter()
        .find(|l| l.compte_numero == compte)
        .ok_or_else(|| refus("ligne de charge ou de produit absente du schéma"))?;
    poser_part(
        conn,
        etab,
        l.id,
        section,
        l.debit_centimes + l.credit_centimes,
        Some("activite"),
        maintenant,
    )
    .await
}

fn libelle_borne(s: &str) -> String {
    s.chars().take(200).collect()
}

impl PgEnt {
    /// Crée un bien en valeur (`immobilisations.gerer`).
    pub async fn cg_creer_immobilisation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerImmobilisationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ImmobilisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 160 {
            return Err(refus("libellé du bien : 1 à 160 caractères"));
        }
        let (c_immo, c_amort) =
            comptes_categorie(&b.categorie).ok_or_else(|| refus("catégorie inconnue"))?;
        if b.cout_centimes <= 0 || b.cout_centimes > 100_000_000_000 {
            return Err(refus(
                "coût : strictement positif, un milliard d'euros au plus",
            ));
        }
        if b.duree_mois.is_some_and(|d| !(1..=600).contains(&d)) {
            return Err(refus("durée d'amortissement : de 1 à 600 mois"));
        }
        let facture = b
            .facture_ref
            .as_deref()
            .map(str::trim)
            .filter(|f| !f.is_empty());
        if facture.is_some_and(|f| f.chars().count() > 120) {
            return Err(refus("référence de facture : 120 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if let Some(s) = b.section_id {
            let ok: Option<i32> = sqlx::query_scalar(
                "SELECT 1 FROM ent_cg_section s JOIN ent_cg_axe a ON a.etablissement_id = s.etablissement_id AND a.id = s.axe_id \
                  WHERE s.etablissement_id = $1 AND s.entite_id = $2 AND s.id = $3 AND a.code = 'activite' AND s.actif",
            )
            .bind(etab)
            .bind(entite)
            .bind(s)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if ok.is_none() {
                return Err(refus("section : une section active de l'axe « activité »"));
            }
        }
        if let Some(s) = b.subvention_id {
            let nature: Option<String> = sqlx::query_scalar(
                "SELECT nature FROM ent_cg_subvention WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
            )
            .bind(etab)
            .bind(entite)
            .bind(s)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match nature.as_deref() {
                None => return Err(refus("subvention inconnue")),
                Some("investissement") => {}
                Some(_) => {
                    return Err(refus(
                        "seule une subvention d'investissement finance un bien",
                    ))
                }
            }
        }
        let mut ids = [Uuid::nil(); 2];
        for (i, numero) in [c_immo, c_amort].into_iter().enumerate() {
            let r: Option<(Uuid, bool)> = sqlx::query_as(
                "SELECT id, actif FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3",
            )
            .bind(etab)
            .bind(entite)
            .bind(numero)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match r {
                Some((id, true)) => ids[i] = id,
                _ => {
                    return Err(conflit(
                        "compte d'immobilisation ou d'amortissement absent ou inactif du plan",
                    ))
                }
            }
        }
        let n = compteur_suivant(&mut tx, etab, entite, "immobilisation").await?;
        let numero = format!("I{n:06}");
        let id = Uuid::new_v4();
        let mode = if b.duree_mois.is_some() {
            "lineaire"
        } else {
            "non_amorti"
        };
        sqlx::query(
            "INSERT INTO ent_cg_immobilisation (id, etablissement_id, entite_id, numero, libelle, categorie, compte_immobilisation_id, \
                    compte_amortissement_id, mise_en_service, cout_centimes, mode, duree_mois, section_id, facture_ref, bien_id, \
                    subvention_id, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(libelle)
        .bind(&b.categorie)
        .bind(ids[0])
        .bind(ids[1])
        .bind(b.mise_en_service)
        .bind(b.cout_centimes)
        .bind(mode)
        .bind(b.duree_mois)
        .bind(b.section_id)
        .bind(facture)
        .bind(b.bien_id)
        .bind(b.subvention_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "immobilisation_creee",
            Some(id),
            Some(&numero.to_lowercase()),
            maintenant,
        )
        .await?;
        let dto = immobilisation_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Les biens en valeur (`immobilisations.lire`), par numéro.
    pub async fn cg_immobilisations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ImmobilisationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<Brute> = sqlx::query_as(&format!(
            "SELECT {COLONNES_IMMO} {JOINTURES_IMMO} WHERE i.etablissement_id = $1 ORDER BY i.numero LIMIT 2000"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(vers_dto).collect())
    }

    /// Plan d'amortissement d'un bien, exercice par exercice (`immobilisations.lire`).
    pub async fn cg_plan_amortissement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PlanAmortissementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let immo = immobilisation_dto(&mut tx, etab, id).await?;
        let (cumul_repris, reprise_le, duree_restante): (i64, Option<NaiveDate>, Option<i32>) = sqlx::query_as(
            "SELECT cumul_repris_centimes, reprise_le, duree_restante_mois FROM ent_cg_immobilisation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let exercices: Vec<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT id, du, au FROM ent_cg_exercice WHERE etablissement_id = $1 AND au >= $2 ORDER BY du",
        )
        .bind(etab)
        .bind(immo.mise_en_service)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ecritures: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT exercice_id, ecriture_id FROM ent_cg_amortissement WHERE etablissement_id = $1 AND immobilisation_id = $2 AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (base, duree, depart) = base_amortissement(
            immo.cout_centimes,
            immo.duree_mois,
            immo.mise_en_service,
            cumul_repris,
            reprise_le,
            duree_restante,
        );
        let mut cumul = cumul_repris;
        let lignes = exercices
            .into_iter()
            .filter(|(_, _, au)| reprise_le.is_none_or(|r| *au >= r))
            .map(|(ex, du, au)| {
                let dotation = dotation_exercice(
                    base,
                    duree,
                    depart,
                    immo.sortie_le,
                    du,
                    au,
                );
                cumul += dotation;
                LignePlanAmortissementDto {
                    exercice_id: ex,
                    du,
                    au,
                    dotation_centimes: dotation,
                    cumul_centimes: cumul,
                    valeur_nette_centimes: immo.cout_centimes - cumul,
                    ecriture_id: ecritures.iter().find(|e| e.0 == ex).map(|e| e.1),
                }
            })
            .collect();
        Ok(PlanAmortissementDto {
            immobilisation: immo,
            lignes,
        })
    }

    /// Enregistre la sortie d'un bien (`immobilisations.gerer`) : cession, rebut, perte ou don. L'amortissement s'arrête à la date de
    /// sortie ; l'écriture de sortie n'est pas proposée dans ce lot.
    pub async fn cg_sortir_immobilisation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &SortirImmobilisationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ImmobilisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        if !matches!(b.motif.as_str(), "cession" | "rebut" | "perte" | "don") {
            return Err(refus("motif de sortie : cession, rebut, perte ou don"));
        }
        match (b.motif.as_str(), b.prix_cession_centimes) {
            ("cession", Some(p)) if (0..=100_000_000_000).contains(&p) => {}
            ("cession", _) => {
                return Err(refus(
                    "prix de cession obligatoire pour une cession (0 ou plus)",
                ))
            }
            (_, None) => {}
            _ => return Err(refus("un prix ne se saisit que pour une cession")),
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(NaiveDate, i64, Option<i32>, Option<NaiveDate>, i64, Option<NaiveDate>, Option<i32>)> = sqlx::query_as(
            "SELECT mise_en_service, cout_centimes, duree_mois, sortie_le, cumul_repris_centimes, reprise_le, duree_restante_mois \
               FROM ent_cg_immobilisation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (mise, cout, duree, deja, cumul_repris, reprise_le, duree_restante) =
            r.ok_or_else(|| refus("immobilisation inconnue"))?;
        if deja.is_some() {
            return Err(conflit("sortie déjà enregistrée"));
        }
        if b.date_sortie < mise {
            return Err(refus("la sortie précède la mise en service"));
        }
        // Une dotation déjà proposée pour une période postérieure à la sortie serait trop forte : la contrepasser d'abord.
        let proposees: Vec<(NaiveDate, NaiveDate, i64)> = sqlx::query_as(
            "SELECT e.du, e.au, a.dotation_centimes FROM ent_cg_amortissement a \
               JOIN ent_cg_exercice e ON e.etablissement_id = a.etablissement_id AND e.id = a.exercice_id \
              WHERE a.etablissement_id = $1 AND a.immobilisation_id = $2 AND a.annule_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (base, duree_calc, depart) =
            base_amortissement(cout, duree, mise, cumul_repris, reprise_le, duree_restante);
        if proposees.iter().any(|(du, au, d)| {
            dotation_exercice(base, duree_calc, depart, Some(b.date_sortie), *du, *au) != *d
        }) {
            return Err(conflit("une dotation déjà proposée dépasse la date de sortie : annulez-la d'abord, puis proposez les dotations de nouveau"));
        }
        sqlx::query(
            "UPDATE ent_cg_immobilisation SET sortie_le = $3, sortie_motif = $4, prix_cession_centimes = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.date_sortie)
        .bind(&b.motif)
        .bind(b.prix_cession_centimes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "immobilisation_sortie",
            Some(id),
            Some(&b.motif),
            maintenant,
        )
        .await?;
        let dto = immobilisation_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Corrige le coût, la mise en service ou la durée d'un bien (`immobilisations.gerer`), tant qu'aucune dotation n'est en
    /// vigueur : annuler d'abord les dotations proposées.
    pub async fn cg_corriger_immobilisation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &CorrigerImmobilisationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ImmobilisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        if !(1..=100_000_000_000).contains(&b.cout_centimes) {
            return Err(refus("coût d'acquisition : plus de 0"));
        }
        if b.duree_mois.is_some_and(|d| !(1..=600).contains(&d)) {
            return Err(refus("durée d'amortissement : de 1 à 600 mois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sortie: Option<Option<NaiveDate>> =
            sqlx::query_scalar("SELECT sortie_le FROM ent_cg_immobilisation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if sortie
            .ok_or_else(|| refus("immobilisation inconnue"))?
            .is_some()
        {
            return Err(conflit("bien sorti : il ne se corrige plus"));
        }
        let en_vigueur: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cg_amortissement WHERE etablissement_id = $1 AND immobilisation_id = $2 AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_vigueur > 0 {
            return Err(conflit(
                "des dotations sont proposées : annulez-les avant de corriger le bien",
            ));
        }
        let repris: bool = sqlx::query_scalar("SELECT reprise_le IS NOT NULL FROM ent_cg_immobilisation WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if repris {
            return Err(conflit("bien repris à la bascule : le sortir puis le reprendre de nouveau"));
        }
        sqlx::query(
            "UPDATE ent_cg_immobilisation SET cout_centimes = $3, mise_en_service = $4, duree_mois = $5, mode = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.cout_centimes)
        .bind(b.mise_en_service)
        .bind(b.duree_mois)
        .bind(if b.duree_mois.is_some() { "lineaire" } else { "non_amorti" })
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "immobilisation_corrigee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = immobilisation_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Annule la dotation d'un bien pour un exercice ouvert (`immobilisations.gerer`), et la quote-part de subvention qui la suivait.
    /// L'écriture en brouillard est supprimée ; une écriture validée est contrepassée (`comptabilite.valider` en plus), sauf si elle
    /// l'est déjà. La ligne reste en trace, et la dotation peut être proposée de nouveau.
    pub async fn cg_annuler_dotation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        exercice: Uuid,
        b: &AnnulerDotationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ImmobilisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let motif = b.motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 120 {
            return Err(refus("motif de 3 à 120 caractères"));
        }
        let peut_valider = self
            .fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_cg_dotations:' || $1::TEXT, 0))",
        )
        .bind(exercice)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let ex: Option<(String, NaiveDate)> = sqlx::query_as(
            "SELECT etat, au FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, au) = ex.ok_or_else(|| refus("exercice inconnu"))?;
        if etat != "ouvert" {
            return Err(conflit(
                "exercice non ouvert : la dotation ne s'annule plus",
            ));
        }
        let dotation: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, ecriture_id FROM ent_cg_amortissement \
              WHERE etablissement_id = $1 AND immobilisation_id = $2 AND exercice_id = $3 AND annule_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (dotation_id, ecriture) =
            dotation.ok_or_else(|| refus("aucune dotation en vigueur pour cet exercice"))?;
        let detacher = defaire_ecriture(
            &mut tx,
            etab,
            actor,
            ecriture,
            peut_valider,
            motif,
            au,
            maintenant,
        )
        .await?;
        sqlx::query(
            "UPDATE ent_cg_amortissement SET annule_le = $3, annule_par_user_id = $4, annulation_motif = $5, \
                    ecriture_id = CASE WHEN $6 THEN NULL ELSE ecriture_id END \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dotation_id)
        .bind(maintenant)
        .bind(actor)
        .bind(motif)
        .bind(detacher)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if detacher {
            supprimer_brouillard(&mut tx, etab, ecriture).await?;
        }
        let reprise: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT r.id, r.ecriture_id FROM ent_cg_subvention_reprise r \
               JOIN ent_cg_immobilisation i ON i.etablissement_id = r.etablissement_id AND i.subvention_id = r.subvention_id \
              WHERE r.etablissement_id = $1 AND i.id = $2 AND r.exercice_id = $3 AND r.annule_le IS NULL FOR UPDATE OF r",
        )
        .bind(etab)
        .bind(id)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((reprise_id, ecriture)) = reprise {
            let detacher = defaire_ecriture(
                &mut tx,
                etab,
                actor,
                ecriture,
                peut_valider,
                motif,
                au,
                maintenant,
            )
            .await?;
            sqlx::query(
                "UPDATE ent_cg_subvention_reprise SET annule_le = $3, annule_par_user_id = $4, annulation_motif = $5, \
                        ecriture_id = CASE WHEN $6 THEN NULL ELSE ecriture_id END \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(reprise_id)
            .bind(maintenant)
            .bind(actor)
            .bind(motif)
            .bind(detacher)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if detacher {
                supprimer_brouillard(&mut tx, etab, ecriture).await?;
            }
        }
        geste(
            &mut tx,
            etab,
            actor,
            "dotation_annulee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = immobilisation_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Propose, en brouillard, les dotations aux amortissements et les quotes-parts de subvention d'un exercice ouvert
    /// (`immobilisations.gerer`). Idempotent : un bien ou une subvention déjà traité pour l'exercice est compté, pas recréé.
    pub async fn cg_proposer_dotations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RapportDotationsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        // Deux propositions simultanées pour un même exercice se succèdent.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_cg_dotations:' || $1::TEXT, 0))",
        )
        .bind(exercice)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let ex: Option<(String, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT etat, du, au FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3",
        )
        .bind(etab)
        .bind(exercice)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, du, au) = ex.ok_or_else(|| refus("exercice inconnu"))?;
        if etat != "ouvert" {
            return Err(conflit("exercice non ouvert : pas de dotation à proposer"));
        }
        let section_defaut = section_par_defaut(&mut tx, etab, entite, maintenant).await?;
        let mut rapport = RapportDotationsDto::default();

        // Dotations.
        let biens: Vec<(Uuid, String, String, i64, Option<i32>, NaiveDate, Option<NaiveDate>, Option<Uuid>, String, String)> =
            sqlx::query_as(
                "SELECT i.id, i.numero, i.libelle, \
                        CASE WHEN i.reprise_le IS NULL THEN i.cout_centimes ELSE i.cout_centimes - i.cumul_repris_centimes END, \
                        CASE WHEN i.reprise_le IS NULL THEN i.duree_mois ELSE i.duree_restante_mois END, \
                        COALESCE(i.reprise_le, i.mise_en_service), i.sortie_le, i.section_id, ca.numero, i.categorie \
                   FROM ent_cg_immobilisation i \
                   JOIN ent_cg_compte ca ON ca.etablissement_id = i.etablissement_id AND ca.id = i.compte_amortissement_id \
                  WHERE i.etablissement_id = $1 AND i.entite_id = $2 AND i.mode = 'lineaire' AND i.mise_en_service <= $3 \
                  ORDER BY i.numero FOR UPDATE OF i",
            )
            .bind(etab)
            .bind(entite)
            .bind(au)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        for (id, numero, libelle, cout, duree, mise, sortie, section, compte_amort, _cat) in biens {
            let deja: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_cg_amortissement WHERE etablissement_id = $1 AND immobilisation_id = $2 AND exercice_id = $3 AND annule_le IS NULL",
            )
            .bind(etab)
            .bind(id)
            .bind(exercice)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if deja.is_some() {
                rapport.deja_proposees += 1;
                continue;
            }
            let dotation = dotation_exercice(cout, duree, mise, sortie, du, au);
            if dotation <= 0 {
                rapport.sans_dotation += 1;
                continue;
            }
            let amortissement_id = Uuid::new_v4();
            let fait = FaitComptable {
                type_fait: "dotation_amortissement".into(),
                fait_id: amortissement_id,
                version: 1,
                date_fait: au,
                date_piece: Some(au),
                piece_ref: Some(format!("Plan d'amortissement {numero}")),
                libelle: libelle_borne(&format!(
                    "Dotation {} {numero} {libelle}",
                    au.format("%d/%m/%Y")
                )),
                journal_code: None,
                parallele: false,
                imputations: vec![ImputationFait {
                    role: "montant".into(),
                    montant_centimes: dotation,
                    compte_numero: Some(compte_amort),
                    tiers_id: None,
                }],
            };
            let e = self
                .cg_comptabiliser_conn(&mut tx, etab, actor, &fait, false, maintenant)
                .await?;
            repartir_ligne(
                &mut tx,
                etab,
                &e,
                "681100",
                section.unwrap_or(section_defaut),
                maintenant,
            )
            .await?;
            sqlx::query(
                "INSERT INTO ent_cg_amortissement (id, etablissement_id, immobilisation_id, exercice_id, dotation_centimes, ecriture_id, \
                        cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(amortissement_id)
            .bind(etab)
            .bind(id)
            .bind(exercice)
            .bind(dotation)
            .bind(e.id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            rapport.proposees.push(DotationProposeeDto {
                objet: numero,
                nature: "dotation".into(),
                montant_centimes: dotation,
                ecriture_id: e.id,
            });
        }

        // Quotes-parts des subventions d'investissement : elles suivent l'amortissement des biens financés.
        let subventions: Vec<(Uuid, String, String, i64)> = sqlx::query_as(
            "SELECT s.id, s.numero, s.objet, s.montant_centimes FROM ent_cg_subvention s \
              WHERE s.etablissement_id = $1 AND s.entite_id = $2 AND s.nature = 'investissement' \
                AND EXISTS (SELECT 1 FROM ent_cg_immobilisation i WHERE i.etablissement_id = s.etablissement_id \
                              AND i.subvention_id = s.id AND i.mode = 'lineaire') \
              ORDER BY s.numero",
        )
        .bind(etab)
        .bind(entite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (sid, numero, objet, montant) in subventions {
            let deja: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_cg_subvention_reprise WHERE etablissement_id = $1 AND subvention_id = $2 AND exercice_id = $3 AND annule_le IS NULL",
            )
            .bind(etab)
            .bind(sid)
            .bind(exercice)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if deja.is_some() {
                rapport.deja_proposees += 1;
                continue;
            }
            let finances: Vec<(i64, Option<i32>, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
                "SELECT cout_centimes, duree_mois, mise_en_service, sortie_le FROM ent_cg_immobilisation \
                  WHERE etablissement_id = $1 AND subvention_id = $2 AND mode = 'lineaire'",
            )
            .bind(etab)
            .bind(sid)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let cout_total: i64 = finances.iter().map(|f| f.0).sum();
            let amorti: i64 = finances
                .iter()
                .map(|(c, d, m, s)| {
                    let fin = s.map_or(au + Duration::days(1), |s| s.min(au + Duration::days(1)));
                    d.map_or(0, |d| cumul_amorti(*c, d, *m, fin))
                })
                .sum();
            if cout_total <= 0 {
                rapport.sans_dotation += 1;
                continue;
            }
            let cumul_du = (i128::from(montant) * i128::from(amorti) * 2 + i128::from(cout_total))
                / (i128::from(cout_total) * 2);
            let deja_vire: i64 = sqlx::query_scalar(
                "SELECT COALESCE(sum(r.montant_centimes), 0)::BIGINT FROM ent_cg_subvention_reprise r \
                   JOIN ent_cg_exercice x ON x.etablissement_id = r.etablissement_id AND x.id = r.exercice_id \
                  WHERE r.etablissement_id = $1 AND r.subvention_id = $2 AND r.annule_le IS NULL AND x.du < $3",
            )
            .bind(etab)
            .bind(sid)
            .bind(du)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let quote_part = (cumul_du as i64).min(montant) - deja_vire;
            if quote_part <= 0 {
                rapport.sans_dotation += 1;
                continue;
            }
            let reprise_id = Uuid::new_v4();
            let fait = FaitComptable {
                type_fait: "quote_part_subvention".into(),
                fait_id: reprise_id,
                version: 1,
                date_fait: au,
                date_piece: Some(au),
                piece_ref: Some(format!("Quote-part de la subvention {numero}")),
                libelle: libelle_borne(&format!(
                    "Quote-part {} {numero} {objet}",
                    au.format("%d/%m/%Y")
                )),
                journal_code: None,
                parallele: false,
                imputations: vec![ImputationFait {
                    role: "montant".into(),
                    montant_centimes: quote_part,
                    compte_numero: None,
                    tiers_id: None,
                }],
            };
            let e = self
                .cg_comptabiliser_conn(&mut tx, etab, actor, &fait, false, maintenant)
                .await?;
            repartir_ligne(&mut tx, etab, &e, "777000", section_defaut, maintenant).await?;
            sqlx::query(
                "INSERT INTO ent_cg_subvention_reprise (id, etablissement_id, subvention_id, exercice_id, montant_centimes, ecriture_id, \
                        cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(reprise_id)
            .bind(etab)
            .bind(sid)
            .bind(exercice)
            .bind(quote_part)
            .bind(e.id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            rapport.proposees.push(DotationProposeeDto {
                objet: numero,
                nature: "quote_part".into(),
                montant_centimes: quote_part,
                ecriture_id: e.id,
            });
        }
        geste(
            &mut tx,
            etab,
            actor,
            "dotations_proposees",
            Some(exercice),
            Some(&rapport.proposees.len().to_string()),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(rapport)
    }

    // ───────────────────────── Subventions ─────────────────────────

    /// Crée une subvention notifiée (`immobilisations.gerer`).
    pub async fn cg_creer_subvention_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerSubventionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SubventionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        let objet = b.objet.trim();
        if objet.is_empty() || objet.chars().count() > 200 {
            return Err(refus("objet : 1 à 200 caractères"));
        }
        if !matches!(b.nature.as_str(), "fonctionnement" | "investissement") {
            return Err(refus("nature : fonctionnement ou investissement"));
        }
        if b.montant_centimes <= 0 || b.montant_centimes > 100_000_000_000 {
            return Err(refus(
                "montant : strictement positif, un milliard d'euros au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if let Some(t) = b.financeur_tiers_id {
            let type_: Option<String> = sqlx::query_scalar(
                "SELECT type FROM ent_cg_tiers WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
            )
            .bind(etab)
            .bind(entite)
            .bind(t)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if type_.as_deref() != Some("financeur") {
                return Err(refus(
                    "financeur : un tiers de type « financeur » de l'entité",
                ));
            }
        }
        let n = compteur_suivant(&mut tx, etab, entite, "subvention").await?;
        let numero = format!("S{n:06}");
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_subvention (id, etablissement_id, entite_id, numero, objet, nature, publique, montant_centimes, \
                    notifiee_le, financeur_tiers_id, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(objet)
        .bind(&b.nature)
        .bind(b.publique)
        .bind(b.montant_centimes)
        .bind(b.notifiee_le)
        .bind(b.financeur_tiers_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "subvention_creee",
            Some(id),
            Some(&numero.to_lowercase()),
            maintenant,
        )
        .await?;
        let dto = subvention_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Les subventions (`immobilisations.lire`), par numéro.
    pub async fn cg_subventions_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<SubventionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<BruteSubvention> = sqlx::query_as(&format!(
            "SELECT {COLONNES_SUBVENTION} FROM ent_cg_subvention s WHERE s.etablissement_id = $1 ORDER BY s.numero LIMIT 2000"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(vers_subvention).collect())
    }

    /// Enregistre une réception (`immobilisations.gerer`), sans dépasser le montant notifié. Pour une subvention
    /// d'investissement, l'encaissement est proposé en brouillard (512 / 131) ; pour le fonctionnement, seul le suivi est tenu.
    pub async fn cg_recevoir_subvention_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RecevoirSubventionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SubventionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let piece = b.piece_ref.trim();
        if piece.is_empty() || piece.chars().count() > 120 {
            return Err(refus("référence de la pièce : 1 à 120 caractères"));
        }
        if b.montant_centimes <= 0 {
            return Err(refus("montant reçu strictement positif"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT numero, nature, montant_centimes, recue_centimes FROM ent_cg_subvention \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (numero, nature, montant, recue) = r.ok_or_else(|| refus("subvention inconnue"))?;
        if recue + b.montant_centimes > montant {
            return Err(conflit("le reçu dépasserait le montant notifié"));
        }
        if nature == "investissement" {
            let fait = FaitComptable {
                type_fait: "subvention_investissement_recue".into(),
                fait_id: Uuid::new_v4(),
                version: 1,
                date_fait: b.date_reception,
                date_piece: Some(b.date_reception),
                piece_ref: Some(piece.to_string()),
                libelle: libelle_borne(&format!("Subvention d'investissement {numero}")),
                journal_code: None,
                parallele: false,
                imputations: vec![ImputationFait {
                    role: "montant".into(),
                    montant_centimes: b.montant_centimes,
                    compte_numero: None,
                    tiers_id: None,
                }],
            };
            self.cg_comptabiliser_conn(&mut tx, etab, actor, &fait, false, maintenant)
                .await?;
        }
        sqlx::query("UPDATE ent_cg_subvention SET recue_centimes = recue_centimes + $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(b.montant_centimes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "subvention_recue",
            Some(id),
            Some(&numero.to_lowercase()),
            maintenant,
        )
        .await?;
        let dto = subvention_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    // ───────────────────────── Fonds dédiés ─────────────────────────

    /// Fixe le fonds dédié d'une subvention de fonctionnement à la clôture d'un exercice (`immobilisations.gerer`).
    pub async fn cg_poser_fonds_dedie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &FondsDedieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FondsDedieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        if b.report_centimes < 0 {
            return Err(refus("report : zéro ou plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let s: Option<(String, i64)> = sqlx::query_as(
            "SELECT nature, montant_centimes FROM ent_cg_subvention WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.subvention_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match s {
            None => return Err(refus("subvention inconnue")),
            Some((n, _)) if n != "fonctionnement" => {
                return Err(refus(
                    "fonds dédiés : subvention de fonctionnement seulement",
                ))
            }
            Some((_, m)) if b.report_centimes > m => {
                return Err(refus("le report dépasse le montant de la subvention"))
            }
            _ => {}
        }
        let ex: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.exercice_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ex.as_deref() != Some("ouvert") {
            return Err(conflit("exercice inconnu ou non ouvert"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_fonds_dedie (id, etablissement_id, subvention_id, exercice_id, report_centimes, maj_par_user_id, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (etablissement_id, subvention_id, exercice_id) \
             DO UPDATE SET report_centimes = EXCLUDED.report_centimes, maj_par_user_id = EXCLUDED.maj_par_user_id, maj_le = EXCLUDED.maj_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(b.subvention_id)
        .bind(b.exercice_id)
        .bind(b.report_centimes)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "fonds_dedie_pose",
            Some(b.subvention_id),
            None,
            maintenant,
        )
        .await?;
        let l = fonds_de(&mut tx, etab, b.exercice_id, Some(b.subvention_id)).await?;
        tx.commit().await.map_err(db)?;
        l.into_iter()
            .next()
            .ok_or_else(|| conflit("fonds dédié introuvable"))
    }

    /// Les fonds dédiés d'un exercice (`immobilisations.lire`) : report de l'exercice et emploi (report de l'exercice précédent).
    pub async fn cg_fonds_dedies_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<Vec<FondsDedieDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = fonds_de(&mut tx, etab, exercice, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}

type BruteSubvention = (Uuid, String, String, String, bool, i64, NaiveDate, i64, i64);

const COLONNES_SUBVENTION: &str = "s.id, s.numero, s.objet, s.nature, s.publique, s.montant_centimes, s.notifiee_le, s.recue_centimes, \
     COALESCE((SELECT sum(r.montant_centimes) FROM ent_cg_subvention_reprise r \
                WHERE r.etablissement_id = s.etablissement_id AND r.subvention_id = s.id AND r.annule_le IS NULL), 0)::BIGINT";

fn vers_subvention(r: BruteSubvention) -> SubventionDto {
    SubventionDto {
        id: r.0,
        numero: r.1,
        objet: r.2,
        nature: r.3,
        publique: r.4,
        montant_centimes: r.5,
        notifiee_le: r.6,
        recue_centimes: r.7,
        reprise_centimes: r.8,
    }
}

async fn subvention_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<SubventionDto, EntDbError> {
    let r: Option<BruteSubvention> = sqlx::query_as(&format!(
        "SELECT {COLONNES_SUBVENTION} FROM ent_cg_subvention s WHERE s.etablissement_id = $1 AND s.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(vers_subvention)
        .ok_or_else(|| refus("subvention inconnue"))
}

/// Fonds dédiés d'un exercice : une ligne par subvention qui en a un cet exercice-là ou l'exercice précédent.
async fn fonds_de(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
    subvention: Option<Uuid>,
) -> Result<Vec<FondsDedieDto>, EntDbError> {
    let rows: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
        "WITH cible AS (SELECT du FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2), \
              precedent AS (SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 AND du < (SELECT du FROM cible) \
                             ORDER BY du DESC LIMIT 1) \
         SELECT s.id, s.numero, \
                COALESCE((SELECT f.report_centimes FROM ent_cg_fonds_dedie f WHERE f.etablissement_id = s.etablissement_id \
                             AND f.subvention_id = s.id AND f.exercice_id = $2), 0)::BIGINT, \
                COALESCE((SELECT f.report_centimes FROM ent_cg_fonds_dedie f WHERE f.etablissement_id = s.etablissement_id \
                             AND f.subvention_id = s.id AND f.exercice_id = (SELECT id FROM precedent)), 0)::BIGINT \
           FROM ent_cg_subvention s \
          WHERE s.etablissement_id = $1 AND s.nature = 'fonctionnement' AND ($3::UUID IS NULL OR s.id = $3) \
            AND EXISTS (SELECT 1 FROM ent_cg_fonds_dedie f WHERE f.etablissement_id = s.etablissement_id AND f.subvention_id = s.id \
                          AND (f.exercice_id = $2 OR f.exercice_id = (SELECT id FROM precedent))) \
          ORDER BY s.numero",
    )
    .bind(etab)
    .bind(exercice)
    .bind(subvention)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(sid, numero, report, emploi)| FondsDedieDto {
            subvention_id: sid,
            subvention_numero: numero,
            exercice_id: exercice,
            emploi_centimes: emploi,
            report_centimes: report,
        })
        .collect())
}

#[cfg(test)]
mod tests_calcul {
    use super::*;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    #[test]
    fn jours_360_et_cumul() {
        assert_eq!(jours_360(d(2026, 9, 1), d(2027, 9, 1)), 360);
        assert_eq!(jours_360(d(2026, 9, 15), d(2026, 10, 1)), 16);
        // Le 31 compte pour 30.
        assert_eq!(jours_360(d(2026, 1, 31), d(2026, 3, 31)), 60);
        // 12 000 € sur 3 ans, mise en service le 1er septembre : un tiers par an.
        assert_eq!(
            cumul_amorti(1_200_000, 36, d(2026, 9, 1), d(2027, 9, 1)),
            400_000
        );
        assert_eq!(
            cumul_amorti(1_200_000, 36, d(2026, 9, 1), d(2029, 9, 1)),
            1_200_000
        );
        // Jamais au-delà du coût, jamais avant la mise en service.
        assert_eq!(
            cumul_amorti(1_200_000, 36, d(2026, 9, 1), d(2040, 1, 1)),
            1_200_000
        );
        assert_eq!(cumul_amorti(1_200_000, 36, d(2026, 9, 1), d(2026, 1, 1)), 0);
    }

    #[test]
    fn dotations_somment_au_cout_sans_derive() {
        // 1 000,01 € sur 7 ans, mise en service le 17 mars : exercices du 1er septembre au 31 août.
        let (cout, duree, mise) = (100_001_i64, 84, d(2026, 3, 17));
        let mut total = 0;
        let mut annee = 2025;
        while annee < 2036 {
            total += dotation_exercice(
                cout,
                Some(duree),
                mise,
                None,
                d(annee, 9, 1),
                d(annee + 1, 8, 31),
            );
            annee += 1;
        }
        assert_eq!(total, cout);
        // Première année : prorata en jours (17/03 → 31/08 = 164 jours sur 2 520).
        let premiere =
            dotation_exercice(cout, Some(duree), mise, None, d(2025, 9, 1), d(2026, 8, 31));
        assert_eq!(premiere, (i128::from(cout) * 164 * 2 + 2520) as i64 / 5040);
        // Bien non amorti : aucune dotation.
        assert_eq!(
            dotation_exercice(cout, None, mise, None, d(2025, 9, 1), d(2026, 8, 31)),
            0
        );
    }

    #[test]
    fn sortie_arrete_l_amortissement() {
        let (cout, duree, mise) = (1_200_000_i64, 36, d(2026, 9, 1));
        let sortie = Some(d(2027, 3, 1));
        // Six mois de la deuxième année seulement.
        let n = dotation_exercice(
            cout,
            Some(duree),
            mise,
            sortie,
            d(2026, 9, 1),
            d(2027, 8, 31),
        );
        assert_eq!(n, 200_000);
        assert_eq!(
            dotation_exercice(
                cout,
                Some(duree),
                mise,
                sortie,
                d(2027, 9, 1),
                d(2028, 8, 31)
            ),
            0
        );
    }

    #[test]
    fn categories_ont_leurs_comptes() {
        for c in CATEGORIES_IMMOBILISATION {
            let (i, a) = comptes_categorie(c).expect(c);
            assert!(i.starts_with('2') && !i.starts_with("28") && a.starts_with("28"));
            assert!(crate::comptabilite_plan::PLAN_ANC
                .iter()
                .any(|(n, _)| *n == i));
            assert!(crate::comptabilite_plan::PLAN_ANC
                .iter()
                .any(|(n, _)| *n == a));
        }
        assert!(comptes_categorie("terrain").is_none());
    }
}
