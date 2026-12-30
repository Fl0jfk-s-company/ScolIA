//! Socle 49 (paie) : **solde de tout compte** d'un contrat qui finit, et son passage au dernier bulletin.
//!
//! * La saisie (`paie.calculer`, jamais pour soi) garde ce que seul un humain sait : faute grave, motif d'exclusion de l'indemnité
//!   de fin de CDD, jours de congés restants, indemnité conventionnelle, brut payé hors de ScolIA.
//! * Au calcul du mois de sortie, l'indemnité de fin de CDD, l'indemnité compensatrice de congés, l'indemnité de rupture et le
//!   préavis entrent au bulletin. **Sans saisie, le calcul est refusé** : un départ ne se paie jamais comme un mois ordinaire.
//! * Valeurs légales lues au référentiel validé (R-RH53). Indemnité de licenciement ou de rupture conventionnelle : montant légal
//!   ou conventionnel, sans cotisations (art. 80 duodecies du CGI ; service-public F987) ; départ volontaire à la retraite : soumise
//!   (service-public F36804). La part supra-légale est ventilée (`ventiler_rupture`) : CSG et CRDS seules, ou cotisations et
//!   impôt au-delà de l'exonération ; la contribution patronale sur la rupture conventionnelle et la mise à la retraite est
//!   calculée au bulletin de sortie (RH19, règles à confirmer [NV]).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh12::{referentiel_a, Charge};
use crate::paie_rh13a::{est_moi, introuvable};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use domain_eleve::paie_rh::{convertir_conges, CONGES_OUVRABLES};
use ent_auth::Action;
use ent_paie as paie;
use ent_types::paie_depart::*;
use ent_types::paie_rh::{PrimeVariable, VariablesSalarie};
use sqlx::PgConnection;
use uuid::Uuid;

const EXCLUSIONS: [&str; 8] = [
    "cdi_propose",
    "saisonnier",
    "usage",
    "etudiant",
    "contrat_aide",
    "faute_grave",
    "rupture_salarie",
    "force_majeure",
];

/// Mois complets d'ancienneté entre `depuis` et le dernier jour du contrat (compris).
pub(crate) fn mois_complets(depuis: NaiveDate, fin: NaiveDate) -> i32 {
    let lendemain = fin.succ_opt().unwrap_or(fin);
    if lendemain <= depuis {
        return 0;
    }
    let mut m =
        (lendemain.year() - depuis.year()) * 12 + lendemain.month() as i32 - depuis.month() as i32;
    if lendemain.day() < depuis.day() {
        m -= 1;
    }
    m.max(0)
}

/// Indemnité légale de licenciement : `fraction_1` de mois par année jusqu'au palier, `fraction_2` au-delà, au prorata des mois.
pub(crate) fn indemnite_licenciement(
    reference_centimes: i64,
    anciennete_mois: i64,
    fraction_1_pm: i64,
    fraction_2_pm: i64,
    palier_annees: i64,
) -> i64 {
    let palier = palier_annees.max(0) * 12;
    let avant = anciennete_mois.clamp(0, palier);
    let apres = (anciennete_mois - palier).max(0);
    // Un seul arrondi par fraction : arrondir d'abord le montant annuel puis le multiplier déforme le total.
    let reference = reference_centimes.max(0);
    paie::montant::rapport(reference, fraction_1_pm.max(0) * avant, 12_000_000)
        + paie::montant::rapport(reference, fraction_2_pm.max(0) * apres, 12_000_000)
}

/// Indemnité compensatrice d'une période de référence : la plus favorable du dixième (au prorata des jours restants sur les jours
/// acquis) et du maintien de salaire (art. L3141-24 et L3141-28).
pub(crate) fn compensatrice_periode(
    brut_periode_centimes: i64,
    taux_dixieme_pm: i64,
    restants_milli: i64,
    acquis_milli: i64,
    salaire_mensuel_centimes: i64,
    diviseur_jour: i64,
) -> i64 {
    if restants_milli <= 0 {
        return 0;
    }
    let total = paie::montant::rapport(
        brut_periode_centimes.max(0),
        taux_dixieme_pm.max(0),
        1_000_000,
    );
    let dixieme = paie::montant::rapport(total, restants_milli, acquis_milli.max(restants_milli));
    let maintien = paie::montant::rapport(
        salaire_mensuel_centimes.max(0),
        restants_milli,
        1000 * diviseur_jour.max(1),
    );
    dixieme.max(maintien)
}

#[derive(sqlx::FromRow)]
struct LigneSolde {
    id: Uuid,
    salarie_id: Uuid,
    contrat_id: Uuid,
    fin_le: NaiveDate,
    motif: String,
    precarite_due: bool,
    anciennete_mois: i32,
    salaire_reference_centimes: i64,
    minimum_legal_centimes: i64,
    indemnite_rupture_centimes: i64,
    indemnite_rupture_soumise: bool,
    preavis_centimes: i64,
    cp_jours_precedents_milli: i64,
    cp_jours_en_cours_milli: i64,
    part_csg_seule_centimes: i64,
    part_soumise_centimes: i64,
    contribution_assiette_centimes: i64,
}

const COLONNES: &str = "id, salarie_id, contrat_id, fin_le, motif, precarite_due, anciennete_mois, salaire_reference_centimes, \
    minimum_legal_centimes, indemnite_rupture_centimes, indemnite_rupture_soumise, preavis_centimes, cp_jours_precedents_milli, \
    cp_jours_en_cours_milli, part_csg_seule_centimes, part_soumise_centimes, contribution_assiette_centimes";

fn avertissements(l: &LigneSolde) -> Vec<String> {
    let mut v = Vec::new();
    if l.indemnite_rupture_centimes > 0 && !l.indemnite_rupture_soumise {
        if l.part_csg_seule_centimes > 0 {
            v.push("part supra-légale : exonérée de cotisations, soumise à la CSG et à la CRDS au bulletin (règle à confirmer par l'expert paie)".into());
        }
        if l.part_soumise_centimes > 0 {
            v.push("part de l'indemnité au-delà de l'exonération : soumise à cotisations et à l'impôt au bulletin".into());
        }
        if l.contribution_assiette_centimes > 0 {
            v.push("contribution patronale sur la rupture calculée au bulletin de sortie : taux à valider au référentiel".into());
        }
    }
    v.push("attestation France Travail : hors de ScolIA (transmise par la déclaration sociale nominative)".into());
    v
}

fn solde_dto(l: LigneSolde) -> SoldeSortieDto {
    SoldeSortieDto {
        avertissements: avertissements(&l),
        id: l.id,
        salarie_id: l.salarie_id,
        contrat_id: l.contrat_id,
        fin_le: l.fin_le,
        motif: l.motif,
        precarite_due: l.precarite_due,
        anciennete_mois: l.anciennete_mois,
        salaire_reference_centimes: l.salaire_reference_centimes,
        minimum_legal_centimes: l.minimum_legal_centimes,
        indemnite_rupture_centimes: l.indemnite_rupture_centimes,
        indemnite_rupture_soumise: l.indemnite_rupture_soumise,
        preavis_centimes: l.preavis_centimes,
        cp_jours_precedents_milli: l.cp_jours_precedents_milli,
        cp_jours_en_cours_milli: l.cp_jours_en_cours_milli,
        part_csg_seule_centimes: l.part_csg_seule_centimes,
        part_soumise_centimes: l.part_soumise_centimes,
        contribution_assiette_centimes: l.contribution_assiette_centimes,
    }
}

/// Ventilation d'une indemnité de rupture (CGI, art. 80 duodecies ; CSS, art. L242-1 et L136-1-1) : (part soumise à la seule CSG,
/// part soumise à cotisations, part exonérée de cotisations). `exempt_impot` : la plus élevée de la part légale ou
/// conventionnelle, du double de la rémunération annuelle précédente et de la moitié de l'indemnité (ces deux dernières limitées
/// à six plafonds annuels). L'exonération de CSG se limite à la part légale ou conventionnelle. Règle à confirmer [NV].
pub(crate) fn ventiler_rupture(
    indemnite: i64,
    legale_ou_conventionnelle: i64,
    remuneration_annuelle: i64,
    six_pass: i64,
) -> (i64, i64, i64) {
    let large = remuneration_annuelle
        .max(0)
        .saturating_mul(2)
        .max(indemnite / 2)
        .min(six_pass);
    let exonere = indemnite.min(legale_ou_conventionnelle.max(large));
    let sans_csg = exonere.min(legale_ou_conventionnelle);
    (exonere - sans_csg, indemnite - exonere, exonere)
}

/// Vrai si un calcul vivant (calculé ou validé) du mois de `jour` contient déjà ce salarié.
async fn mois_deja_calcule(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_paie_bulletin b JOIN ent_paie_calcul k \
           ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
          WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND k.etat IN ('calcule', 'valide') AND k.annee = $3 AND k.mois = $4)",
    )
    .bind(etab)
    .bind(salarie)
    .bind(jour.year())
    .bind(jour.month() as i32)
    .fetch_one(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Établit le solde de tout compte d'un contrat qui a une date de fin (`paie.calculer`) ; jamais pour soi (R-RH41).
    pub async fn paie_solde_etablir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        s: &EtablirSoldeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SoldeSortieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let jours = [
            s.cp_jours_precedents_milli,
            s.cp_jours_en_cours_milli,
            s.cp_jours_acquis_en_cours_milli,
        ];
        if jours.iter().any(|j| !(0..=100_000).contains(j)) {
            return Err(refus("jours de congés hors bornes"));
        }
        if s.cp_jours_en_cours_milli > s.cp_jours_acquis_en_cours_milli {
            return Err(refus(
                "les jours restant à prendre ne dépassent pas les jours acquis de la période en cours",
            ));
        }
        let montants = [
            s.indemnite_rupture_centimes.unwrap_or(0),
            s.salaire_reference_centimes.unwrap_or(0),
            s.preavis_centimes,
            s.brut_hors_scolia_centimes,
            s.brut_hors_scolia_en_cours_centimes,
            s.brut_hors_scolia_precedent_centimes,
            s.indemnite_conventionnelle_centimes.unwrap_or(0),
            s.remuneration_annuelle_precedente_centimes.unwrap_or(0),
        ];
        if montants.iter().any(|m| !(0..=1_000_000_000).contains(m)) {
            return Err(refus("montant hors bornes"));
        }
        if s.precarite_exclusion
            .as_deref()
            .is_some_and(|x| !EXCLUSIONS.contains(&x))
        {
            return Err(refus(
                "motif d'exclusion de l'indemnité de fin de contrat inconnu",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type K = (
            Uuid,
            String,
            NaiveDate,
            Option<NaiveDate>,
            Option<NaiveDate>,
            Option<String>,
        );
        let k: Option<K> = sqlx::query_as(
            "SELECT salarie_id, type_contrat, anciennete_du, au, fin_le, fin_motif FROM ent_rh_contrat \
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('signe', 'en_cours', 'rompu', 'termine') FOR UPDATE",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (salarie, type_contrat, anciennete_du, au, fin_le, fin_motif) =
            k.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(EntDbError::Forbidden);
        }
        let Some(fin) = [au, fin_le].into_iter().flatten().min() else {
            return Err(conflit(
                "ce contrat n'a pas de date de fin : l'enregistrer d'abord",
            ));
        };
        let motif = match fin_motif {
            Some(m) if fin_le == Some(fin) => m,
            _ => "echeance_terme".to_string(),
        };
        if mois_deja_calcule(&mut tx, etab, salarie, fin).await? {
            return Err(conflit(
                "la paie du mois de sortie est déjà calculée : l'annuler d'abord ; si elle est validée, régler hors de ScolIA",
            ));
        }
        let precarite_due = type_contrat == "cdd"
            && s.precarite_exclusion.is_none()
            && !s.faute_grave
            && !matches!(
                motif.as_str(),
                "demission" | "depart_retraite" | "rupture_periode_essai"
            );
        let (employeur,): (Uuid,) = sqlx::query_as(
            "SELECT employeur_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let r = referentiel_a(&mut tx, etab, employeur, fin).await?;
        let v = |code: &str, cle: &str| {
            r.get(code, cle).map(|x| x.valeur).ok_or_else(|| {
                conflit("valeurs de fin de contrat non validées au référentiel (cdd_*, licenciement_*, retraite_depart_mois, indemnite_rupture_exoneration_max)")
            })
        };

        let anciennete = mois_complets(anciennete_du, fin);
        let licenciement = !s.faute_grave
            && (motif == "licenciement"
                || motif == "rupture_conventionnelle"
                || (motif == "depart_retraite" && s.mise_a_la_retraite));
        let depart_volontaire = motif == "depart_retraite" && !s.mise_a_la_retraite;
        // Salaire de référence : le plus favorable de la moyenne des douze et des trois derniers bulletins (R1234-4).
        let bruts: Vec<i64> = sqlx::query_scalar(
            "SELECT b.brut_centimes FROM ent_paie_bulletin b JOIN ent_paie_calcul k \
               ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
              WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND b.contrat_id = $3 AND k.etat = 'valide' \
              ORDER BY k.annee DESC, k.mois DESC LIMIT 12",
        )
        .bind(etab)
        .bind(salarie)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let moyenne = |n: usize| {
            let l: Vec<i64> = bruts.iter().take(n).copied().collect();
            if l.is_empty() {
                0
            } else {
                paie::montant::rapport(l.iter().sum(), 1, l.len() as i64)
            }
        };
        let reference = moyenne(12)
            .max(moyenne(3))
            .max(s.salaire_reference_centimes.unwrap_or(0));
        let minimum = if licenciement {
            let seuil = v("licenciement_anciennete_min_mois", "")?;
            if motif == "licenciement" && i64::from(anciennete) < seuil {
                0
            } else {
                indemnite_licenciement(
                    reference,
                    i64::from(anciennete),
                    v("licenciement_fraction_1", "")?,
                    v("licenciement_fraction_2", "")?,
                    v("licenciement_palier_annees", "")?,
                )
            }
        } else if depart_volontaire {
            let mut fraction = 0i64;
            for annees in [10i64, 15, 20, 30] {
                if i64::from(anciennete) >= annees * 12 {
                    fraction = v("retraite_depart_mois", &annees.to_string())?;
                }
            }
            paie::montant::rapport(reference, fraction, 1_000_000)
        } else {
            0
        };
        if (licenciement || depart_volontaire) && anciennete > 0 && reference == 0 {
            return Err(conflit(
                "aucun bulletin validé : saisir le salaire de référence",
            ));
        }
        let conventionnelle = s.indemnite_conventionnelle_centimes.unwrap_or(0);
        let plancher = if licenciement || depart_volontaire {
            minimum.max(conventionnelle)
        } else {
            minimum
        };
        let indemnite = match s.indemnite_rupture_centimes {
            None => plancher,
            Some(x) if x < plancher => {
                return Err(refus(
                    "indemnité inférieure au minimum légal ou conventionnel",
                ));
            }
            Some(x) if x > 0 && !(licenciement || depart_volontaire) => {
                return Err(refus(
                    "aucune indemnité de rupture légale pour ce motif : passer par une prime décidée",
                ));
            }
            Some(x) => x,
        };
        let soumise = depart_volontaire;
        // Rupture conventionnelle d'un salarié qui a droit à une pension : indemnité entièrement soumise.
        let tout_soumis =
            !soumise && motif == "rupture_conventionnelle" && s.droit_pension_retraite;
        let (mut csg_seule, mut part_soumise, mut assiette_contribution) = (0i64, 0i64, 0i64);
        if tout_soumis {
            part_soumise = indemnite;
        } else if !soumise && indemnite > 0 {
            let deux_pass = v("indemnite_rupture_exoneration_max", "")?;
            if indemnite > deux_pass {
                return Err(refus(
                    "indemnité au-delà du plafond d'exonération : à traiter hors de ScolIA",
                ));
            }
            let annuelle = match s.remuneration_annuelle_precedente_centimes {
                Some(x) => x,
                None => {
                    let (somme, nb): (i64, i64) = sqlx::query_as(
                        "SELECT COALESCE(sum(b.brut_centimes), 0)::BIGINT, count(*)::BIGINT FROM ent_paie_bulletin b \
                           JOIN ent_paie_calcul k ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
                          WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND k.etat = 'valide' AND k.annee = $3",
                    )
                    .bind(etab)
                    .bind(salarie)
                    .bind(fin.year() - 1)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                    if nb >= 12 {
                        somme
                    } else {
                        somme.max(reference.saturating_mul(12))
                    }
                }
            };
            let (c, p, exonere) =
                ventiler_rupture(indemnite, plancher, annuelle, deux_pass.saturating_mul(3));
            csg_seule = c;
            part_soumise = p;
            if motif == "rupture_conventionnelle"
                || (motif == "depart_retraite" && s.mise_a_la_retraite)
            {
                assiette_contribution = exonere;
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_solde_sortie (id, etablissement_id, salarie_id, contrat_id, fin_le, motif, precarite_due, \
             anciennete_mois, salaire_reference_centimes, minimum_legal_centimes, indemnite_rupture_centimes, \
             indemnite_rupture_soumise, preavis_centimes, cp_jours_precedents_milli, cp_jours_en_cours_milli, \
             cp_jours_acquis_en_cours_milli, brut_hors_scolia_centimes, brut_hors_scolia_en_cours_centimes, \
             brut_hors_scolia_precedent_centimes, cree_par, cree_le, indemnite_conventionnelle_centimes, \
             part_csg_seule_centimes, part_soumise_centimes, contribution_assiette_centimes, droit_pension_retraite) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, \
             $23, $24, $25, $26)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(contrat)
        .bind(fin)
        .bind(&motif)
        .bind(precarite_due)
        .bind(anciennete)
        .bind(reference)
        .bind(minimum)
        .bind(indemnite)
        .bind(soumise)
        .bind(s.preavis_centimes)
        .bind(s.cp_jours_precedents_milli)
        .bind(s.cp_jours_en_cours_milli)
        .bind(s.cp_jours_acquis_en_cours_milli)
        .bind(s.brut_hors_scolia_centimes)
        .bind(s.brut_hors_scolia_en_cours_centimes)
        .bind(s.brut_hors_scolia_precedent_centimes)
        .bind(actor)
        .bind(maintenant)
        .bind(conventionnelle)
        .bind(csg_seule)
        .bind(part_soumise)
        .bind(assiette_contribution)
        .bind(s.droit_pension_retraite)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505")) {
                conflit("un solde existe déjà pour ce contrat : l'annuler d'abord")
            } else {
                db(e)
            }
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "solde_sortie_etabli",
            Some(salarie),
            Some(id),
            Some(&motif),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(solde_dto(LigneSolde {
            id,
            salarie_id: salarie,
            contrat_id: contrat,
            fin_le: fin,
            motif,
            precarite_due,
            anciennete_mois: anciennete,
            salaire_reference_centimes: reference,
            minimum_legal_centimes: minimum,
            indemnite_rupture_centimes: indemnite,
            indemnite_rupture_soumise: soumise,
            preavis_centimes: s.preavis_centimes,
            cp_jours_precedents_milli: s.cp_jours_precedents_milli,
            cp_jours_en_cours_milli: s.cp_jours_en_cours_milli,
            part_csg_seule_centimes: csg_seule,
            part_soumise_centimes: part_soumise,
            contribution_assiette_centimes: assiette_contribution,
        }))
    }

    /// Les soldes en vigueur d'un salarié (`paie.bulletins.lire`) ; jamais pour soi.
    pub async fn paie_soldes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<SoldeSortieDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(introuvable());
        }
        let l: Vec<LigneSolde> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_paie_solde_sortie WHERE etablissement_id = $1 AND salarie_id = $2 \
              AND annule_le IS NULL ORDER BY fin_le DESC, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(solde_dto).collect())
    }

    /// Annule un solde saisi par erreur (`paie.calculer`), tant que le mois de sortie n'est pas calculé.
    pub async fn paie_solde_annuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT salarie_id, fin_le FROM ent_paie_solde_sortie WHERE etablissement_id = $1 AND id = $2 \
              AND annule_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (salarie, fin) = l.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(EntDbError::Forbidden);
        }
        if mois_deja_calcule(&mut tx, etab, salarie, fin).await? {
            return Err(conflit(
                "la paie du mois de sortie est déjà calculée : l'annuler d'abord",
            ));
        }
        sqlx::query(
            "UPDATE ent_paie_solde_sortie SET annule_par = $3, annule_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "solde_sortie_annule",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// Contrats de l'employeur qui finissent dans le mois : (salarié, contrat, dernier jour).
pub(crate) async fn sorties_du_mois(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Vec<(Uuid, Uuid, NaiveDate)>, EntDbError> {
    sqlx::query_as(
        "SELECT k.salarie_id, k.id, LEAST(k.au, k.fin_le) FROM ent_rh_contrat k JOIN ent_rh_salarie s \
           ON s.etablissement_id = k.etablissement_id AND s.id = k.salarie_id \
          WHERE k.etablissement_id = $1 AND s.employeur_id = $2 AND k.etat IN ('signe', 'en_cours', 'rompu', 'termine') \
            AND LEAST(k.au, k.fin_le) BETWEEN $3 AND $4 AND k.du <= $4",
    )
    .bind(etab)
    .bind(employeur)
    .bind(debut)
    .bind(fin)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Les lignes du solde à porter au bulletin du mois de sortie. `Err(motif)` : ce qui manque, à lister avec les autres blocages.
pub(crate) async fn lignes_de_sortie(
    conn: &mut PgConnection,
    etab: Uuid,
    charge: &Charge,
    fin_contrat: NaiveDate,
    variables: &VariablesSalarie,
    r: &paie::Referentiel,
    debut: NaiveDate,
) -> Result<Result<Vec<PrimeVariable>, String>, EntDbError> {
    let matricule = &charge.matricule;
    type S = (
        bool,
        i64,
        bool,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        NaiveDate,
    );
    let s: Option<S> = sqlx::query_as(
        "SELECT precarite_due, indemnite_rupture_centimes, indemnite_rupture_soumise, preavis_centimes, \
                cp_jours_precedents_milli, cp_jours_en_cours_milli, cp_jours_acquis_en_cours_milli, brut_hors_scolia_centimes, \
                brut_hors_scolia_en_cours_centimes, brut_hors_scolia_precedent_centimes, fin_le \
           FROM ent_paie_solde_sortie WHERE etablissement_id = $1 AND contrat_id = $2 AND annule_le IS NULL",
    )
    .bind(etab)
    .bind(charge.contrat)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((
        precarite_due,
        rupture,
        soumise,
        preavis,
        j_prec,
        j_cours,
        j_acquis,
        hors,
        hors_cours,
        hors_prec,
        fin_solde,
    )) = s
    else {
        return Ok(Err(format!(
            "salarié {matricule} : le contrat finit le {fin_contrat} : établir le solde de tout compte avant de calculer"
        )));
    };
    if fin_solde != fin_contrat {
        return Ok(Err(format!(
            "salarié {matricule} : la date de fin a changé depuis le solde : l'annuler et l'établir à nouveau"
        )));
    }

    // Brut du mois de sortie avant les indemnités de fin, par le moteur lui-même.
    let mut e = charge.entrees.clone();
    e.absences = variables
        .absences
        .iter()
        .filter_map(|a| {
            let nature = match a.nature.as_str() {
                "non_remuneree" => paie::NatureAbsence::NonRemuneree,
                "arret" => paie::NatureAbsence::Arret,
                _ => return None,
            };
            Some(paie::Absence {
                nature,
                heures_centiemes: a.heures_centiemes,
            })
        })
        .collect();
    let heures = |l: &[ent_types::paie_rh::HeuresVariable]| -> Vec<paie::HeuresMajorees> {
        l.iter()
            .map(|h| paie::HeuresMajorees {
                heures_centiemes: h.heures_centiemes,
                majoration_pm: h.majoration_pm,
            })
            .collect()
    };
    e.heures_supplementaires = heures(&variables.heures_supplementaires);
    e.heures_complementaires = heures(&variables.heures_complementaires);
    e.primes = variables
        .primes
        .iter()
        .map(|p| paie::Prime {
            code: p.code.clone(),
            montant_centimes: p.montant_centimes,
            soumise: p.soumise,
        })
        .collect();
    let Ok(bulletin) = paie::calculer(&e, r, &paie::Cumuls::vides(debut.year())) else {
        return Ok(Err(format!(
            "salarié {matricule} : le brut du mois de sortie ne se calcule pas (référentiel incomplet ou variables hors bornes)"
        )));
    };
    let brut_mois = bulletin.brut_centimes;

    // Périodes de référence des congés : 1er juin au 31 mai.
    let annee = if debut.month() >= 6 {
        debut.year()
    } else {
        debut.year() - 1
    };
    let debut_cours = NaiveDate::from_ymd_opt(annee, 6, 1).unwrap_or(debut);
    let debut_prec = debut_cours
        .checked_sub_months(Months::new(12))
        .unwrap_or(debut_cours);
    let (total, en_cours, precedent, bulletins, du): (i64, i64, i64, i64, NaiveDate) = sqlx::query_as(
        "SELECT COALESCE(sum(b.brut_centimes), 0)::BIGINT, \
                COALESCE(sum(b.brut_centimes) FILTER (WHERE make_date(k.annee, k.mois, 1) >= $5), 0)::BIGINT, \
                COALESCE(sum(b.brut_centimes) FILTER (WHERE make_date(k.annee, k.mois, 1) >= $6 AND make_date(k.annee, k.mois, 1) < $5), 0)::BIGINT, \
                count(b.id)::BIGINT, c.du \
           FROM ent_rh_contrat c \
           LEFT JOIN (ent_paie_bulletin b JOIN ent_paie_calcul k ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
                        AND k.etat = 'valide' AND make_date(k.annee, k.mois, 1) < $4) \
             ON b.etablissement_id = c.etablissement_id AND b.contrat_id = c.id \
          WHERE c.etablissement_id = $1 AND c.id = $2 AND c.salarie_id = $3 GROUP BY c.du",
    )
    .bind(etab)
    .bind(charge.contrat)
    .bind(charge.salarie)
    .bind(debut)
    .bind(debut_cours)
    .bind(debut_prec)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let mois_attendus =
        i64::from((debut.year() - du.year()) * 12 + debut.month() as i32 - du.month() as i32)
            .max(0);

    let v = |code: &str| r.get(code, "").map(|x| x.valeur);
    let (csg_seule, part_soumise, assiette_contribution): (i64, i64, i64) = sqlx::query_as(
        "SELECT part_csg_seule_centimes, part_soumise_centimes, contribution_assiette_centimes FROM ent_paie_solde_sortie \
          WHERE etablissement_id = $1 AND contrat_id = $2 AND annule_le IS NULL",
    )
    .bind(etab)
    .bind(charge.contrat)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if assiette_contribution > 0 && v("contribution_rupture_taux").is_none() {
        return Ok(Err(format!(
            "salarié {matricule} : valeur à valider au référentiel : contribution_rupture_taux"
        )));
    }
    let mut lignes = Vec::new();
    let mut precarite = 0i64;
    if precarite_due {
        if bulletins < mois_attendus && hors == 0 {
            return Ok(Err(format!(
                "salarié {matricule} : des mois du contrat n'ont pas de bulletin dans ScolIA : saisir au solde le brut payé hors de ScolIA"
            )));
        }
        let Some(taux) = v("cdd_taux_precarite") else {
            return Ok(Err(format!(
                "salarié {matricule} : valeur à valider au référentiel : cdd_taux_precarite"
            )));
        };
        precarite = paie::montant::rapport(total + hors + brut_mois, taux, 1_000_000);
        lignes.push(("indemnite_precarite", precarite, true));
    }
    // Les jours sont saisis dans le décompte de l'employeur (celui des compteurs) ; l'indemnité se calcule en ouvrables.
    let (_, mode) = crate::paie_rh3b::mode_conges(&mut *conn, etab, charge.salarie).await?;
    let ouvrables = |j: i64| convertir_conges(j, &mode, CONGES_OUVRABLES);
    let (j_prec, j_cours, j_acquis) = (ouvrables(j_prec), ouvrables(j_cours), ouvrables(j_acquis));
    if j_prec + j_cours > 0 {
        let (Some(taux), Some(droit), Some(diviseur), Some(inclus)) = (
            v("cp_taux_dixieme"),
            v("cp_jours_droit_annuel"),
            v("cp_diviseur_jour_ouvrable"),
            v("cp_precarite_dans_assiette"),
        ) else {
            return Ok(Err(format!(
                "salarié {matricule} : valeurs à valider au référentiel (cp_taux_dixieme, cp_jours_droit_annuel, cp_diviseur_jour_ouvrable, cp_precarite_dans_assiette)"
            )));
        };
        let base_cours =
            en_cours + hors_cours + brut_mois + if inclus == 1 { precarite } else { 0 };
        let salaire = charge.entrees.salaire_base_centimes;
        // Jours acquis sur la période précédente : 2,5 jours par mois de contrat de cette période, dans la limite du droit annuel.
        let entree = du.max(debut_prec);
        let mois_prec = i64::from(
            (debut_cours.year() - entree.year()) * 12 + debut_cours.month() as i32
                - entree.month() as i32,
        )
        .clamp(0, 12);
        let acquis_prec = (mois_prec * droit * 1000 / 12)
            .min(droit * 1000)
            .max(j_prec);
        let montant =
            compensatrice_periode(
                precedent + hors_prec,
                taux,
                j_prec,
                acquis_prec,
                salaire,
                diviseur,
            ) + compensatrice_periode(base_cours, taux, j_cours, j_acquis, salaire, diviseur);
        lignes.push(("indemnite_conges_payes", montant, true));
    }
    lignes.push((
        "indemnite_rupture",
        rupture - csg_seule - part_soumise,
        soumise,
    ));
    lignes.push((paie::catalogue::PRIME_RUPTURE_CSG_SEULE, csg_seule, false));
    lignes.push(("indemnite_rupture_imposable", part_soumise, true));
    lignes.push((
        paie::catalogue::PRIME_ASSIETTE_CONTRIBUTION_RUPTURE,
        assiette_contribution,
        false,
    ));
    lignes.push(("indemnite_preavis", preavis, true));
    Ok(Ok(lignes
        .into_iter()
        .filter(|(_, m, _)| *m > 0)
        .map(|(code, montant_centimes, soumise)| PrimeVariable {
            code: code.to_string(),
            montant_centimes,
            soumise,
        })
        .collect()))
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn anciennete_en_mois_complets() {
        assert_eq!(mois_complets(d(2026, 1, 1), d(2026, 8, 31)), 8);
        assert_eq!(mois_complets(d(2026, 1, 1), d(2026, 8, 30)), 7);
        assert_eq!(mois_complets(d(2016, 9, 1), d(2028, 8, 31)), 144);
    }

    #[test]
    fn licenciement_deux_fractions() {
        // 2 000 € : 12 ans = 10 × 500 € + 2 × 666,67 €.
        assert_eq!(
            indemnite_licenciement(200_000, 144, 250_000, 333_333, 10),
            500_000 + 133_333
        );
        // 8 mois : 500 € × 8 / 12.
        assert_eq!(
            indemnite_licenciement(200_000, 8, 250_000, 333_333, 10),
            33_333
        );
    }

    #[test]
    fn rupture_supra_legale_ventilee() {
        // 30 000 € dont 10 000 € légaux, 25 000 € de rémunération annuelle : tout est exonéré de cotisations, 20 000 € de CSG.
        assert_eq!(
            ventiler_rupture(3_000_000, 1_000_000, 2_500_000, 28_836_000),
            (2_000_000, 0, 3_000_000)
        );
        // 90 000 € avec 10 000 € annuels : exonéré jusqu'à la moitié (45 000 €).
        assert_eq!(
            ventiler_rupture(9_000_000, 1_000_000, 1_000_000, 28_836_000),
            (3_500_000, 4_500_000, 4_500_000)
        );
        // Au minimum légal : rien à ventiler.
        assert_eq!(
            ventiler_rupture(1_000_000, 1_000_000, 0, 28_836_000),
            (0, 0, 1_000_000)
        );
    }

    #[test]
    fn compensatrice_le_plus_favorable() {
        // 10 % de 20 000 € = 2 000 € pour 25 jours acquis, 5 restants = 400 € ; maintien 2 000 € / 26 × 5 = 384,62 €.
        assert_eq!(
            compensatrice_periode(2_000_000, 100_000, 5_000, 25_000, 200_000, 26),
            40_000
        );
        assert_eq!(
            compensatrice_periode(0, 100_000, 5_000, 25_000, 200_000, 26),
            38_462
        );
        assert_eq!(
            compensatrice_periode(2_000_000, 100_000, 0, 25_000, 200_000, 26),
            0
        );
    }
}
