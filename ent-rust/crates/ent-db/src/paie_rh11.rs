//! Socle 49 (paie), lot RH11 (`docs/socles/49_PAIE.md` §34.3 point 2, §34.13 ; RHP-280 à RHP-282 ; R-RH51 à R-RH53) : référentiels
//! datés et sourcés du calcul de la paie.
//!
//! * **Aucun taux, plafond ni montant réglementaire dans le code** (R-RH53) : le catalogue ci-dessous ne fixe que les *codes*, leur
//!   *unité* et leur *portée* ; les valeurs sont saisies, datées, sourcées, puis **validées par une autre personne** que le saisisseur.
//! * Référentiel de **plateforme** (national et convention EPNL) : appels système (`paie_parametre_*`), jamais une route
//!   utilisateur ; lecture ouverte à `rh.parametrer`. Paramètres **de l'employeur** (AT/MP, versement mobilité, effectif,
//!   prévoyance, mutuelle) : saisis et validés par deux comptes distincts détenant `rh.parametrer`, cloisonnés par établissement.
//! * Une valeur validée **ne se réécrit jamais** : une nouvelle version ferme la précédente (la veille de son début) ou, si elle
//!   est rétroactive (CRH-64), la **remplace** ; l'ancienne reste lisible par son identifiant pour rejouer un vieux mois (R-RH51).
//! * Entiers seulement : centimes, millionièmes (taux, coefficients), nombres. Jamais de flottant.
//!
//! Hors de ce lot : rubriques, formules et moteur (RH12), saisie par écran (RH12 et suivants).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Paramètre de plateforme connu : (code, unité, convention EPNL ?, dimension `cle` obligatoire ?).
pub const CATALOGUE_NATIONAL: &[(&str, &str, bool, bool)] = &[
    ("plafond_ss_mensuel", "centimes", false, false),
    ("plafond_ss_annuel", "centimes", false, false),
    ("smic_horaire", "centimes", false, false),
    ("rgdu_tmin", "millioniemes", false, false),
    ("rgdu_tdelta_moins_50", "millioniemes", false, false),
    ("rgdu_tdelta_50_et_plus", "millioniemes", false, false),
    ("rgdu_puissance", "millioniemes", false, false),
    ("rgdu_seuil_smic", "millioniemes", false, false),
    ("rgdu_smic_horaire", "centimes", false, false),
    ("rgdu_at_mp_max", "millioniemes", false, false),
    ("rgdu_retraite_compl_max", "millioniemes", false, false),
    (
        "apprenti_seuil_smic_anterieur",
        "millioniemes",
        false,
        false,
    ),
    ("exoneration_ir_apprenti_plafond", "centimes", false, false),
    ("taux_csg_deductible", "millioniemes", false, false),
    ("taux_csg_non_deductible", "millioniemes", false, false),
    ("taux_crds", "millioniemes", false, false),
    ("abattement_csg_crds", "millioniemes", false, false),
    (
        "taux_vieillesse_plafonnee_sal",
        "millioniemes",
        false,
        false,
    ),
    (
        "taux_vieillesse_plafonnee_pat",
        "millioniemes",
        false,
        false,
    ),
    (
        "taux_vieillesse_deplafonnee_sal",
        "millioniemes",
        false,
        false,
    ),
    (
        "taux_vieillesse_deplafonnee_pat",
        "millioniemes",
        false,
        false,
    ),
    ("taux_maladie_pat", "millioniemes", false, false),
    (
        "taux_allocations_familiales_pat",
        "millioniemes",
        false,
        false,
    ),
    ("taux_chomage_pat", "millioniemes", false, false),
    ("taux_ags_pat", "millioniemes", false, false),
    ("taux_retraite_compl_sal", "millioniemes", false, true),
    ("taux_retraite_compl_pat", "millioniemes", false, true),
    ("grille_neutre_pas", "millioniemes", false, true),
    // RH12 : paramètres lus par le moteur de calcul (`ent-paie::codes`), cloisonnés par le test `catalogue_couvre_le_moteur`.
    ("plafond_ss_horaire", "centimes", false, false),
    ("heures_temps_plein_mensuelles", "nombre", false, false),
    ("annualisation_heures_annuelles", "nombre", false, false),
    ("pss_multiple_t2", "millioniemes", false, false),
    ("pss_multiple_chomage", "millioniemes", false, false),
    ("pss_multiple_csg", "millioniemes", false, false),
    ("taux_maladie_pat_haut", "millioniemes", false, false),
    ("seuil_maladie_pat_smic", "millioniemes", false, false),
    (
        "taux_allocations_familiales_pat_haut",
        "millioniemes",
        false,
        false,
    ),
    (
        "seuil_allocations_familiales_smic",
        "millioniemes",
        false,
        false,
    ),
    ("taux_apec_sal", "millioniemes", false, false),
    ("taux_apec_pat", "millioniemes", false, false),
    ("taux_fnal_moins_50", "millioniemes", false, false),
    ("taux_fnal_50_et_plus", "millioniemes", false, false),
    ("taux_csa", "millioniemes", false, false),
    ("taux_formation_moins_11", "millioniemes", false, false),
    ("taux_formation_11_et_plus", "millioniemes", false, false),
    ("taux_dialogue_social", "millioniemes", false, false),
    ("taux_cpf_cdd", "millioniemes", false, false),
    ("seuil_effectif_11", "nombre", false, false),
    ("seuil_effectif_50", "nombre", false, false),
    ("apprenti_seuil_smic", "millioniemes", false, false),
    ("stagiaire_taux_franchise", "millioniemes", false, false),
    ("hs_reduction_sal_taux", "millioniemes", false, false),
    ("hs_exoneration_ir_plafond", "centimes", false, false),
    ("contingent_heures_sup", "nombre", false, false),
    ("ccn_minimum_hierarchique", "centimes", true, true),
    ("ccn_valeur_point", "centimes", true, false),
    // Temps de travail (migration 2999) : valeurs légales publiques, valeurs conventionnelles à confirmer. Pas encore lus par le moteur.
    ("majoration_hs", "millioniemes", false, true),
    (
        "majoration_hs_plancher_accord",
        "millioniemes",
        false,
        false,
    ),
    ("majoration_hc", "millioniemes", false, true),
    ("plafond_hc_legal", "millioniemes", false, false),
    ("plafond_hc_accord", "millioniemes", false, false),
    ("duree_legale_hebdo", "nombre", false, false),
    ("ccn_majoration_hs", "millioniemes", true, true),
    ("ccn_contingent_heures_sup", "nombre", true, false),
    ("maintien_legal_taux_1", "millioniemes", false, false),
    ("maintien_legal_taux_2", "millioniemes", false, false),
    ("maintien_legal_jours_base", "nombre", false, false),
    ("maintien_legal_carence_jours", "nombre", false, false),
    ("maintien_legal_anciennete_min", "nombre", false, false),
    ("maintien_legal_jours_par_5_ans", "nombre", false, false),
    ("maintien_legal_jours_max", "nombre", false, false),
    ("cp_taux_dixieme", "millioniemes", false, false),
    ("cp_jours_droit_annuel", "nombre", false, false),
    ("cp_diviseur_jour_ouvrable", "nombre", false, false),
    ("ccn_majoration_nuit", "millioniemes", true, false),
    ("ccn_majoration_dimanche", "millioniemes", true, false),
    ("ccn_majoration_ferie", "millioniemes", true, false),
    ("ccn_prime_anciennete", "millioniemes", true, true),
    ("ccn_maintien_taux_1", "millioniemes", true, false),
    ("ccn_maintien_taux_2", "millioniemes", true, false),
    ("ccn_maintien_jours_base", "nombre", true, false),
    ("ccn_maintien_carence_jours", "nombre", true, false),
    ("ccn_maintien_anciennete_min", "nombre", true, false),
    ("ccn_maintien_jours_par_5_ans", "nombre", true, false),
    ("ccn_maintien_jours_max", "nombre", true, false),
    ("taxe_salaires_taux_1", "millioniemes", false, false),
    ("taxe_salaires_taux_2", "millioniemes", false, false),
    ("taxe_salaires_taux_3", "millioniemes", false, false),
    ("taxe_salaires_seuil_1", "centimes", false, false),
    ("taxe_salaires_seuil_2", "centimes", false, false),
    ("taxe_salaires_abattement", "centimes", false, false),
    ("taxe_salaires_franchise", "centimes", false, false),
    ("taxe_salaires_decote_plafond", "centimes", false, false),
    // Solde de tout compte (migration 3085) : lus par `paie_rh_depart`.
    ("cdd_taux_precarite", "millioniemes", false, false),
    ("cp_precarite_dans_assiette", "nombre", false, false),
    ("licenciement_anciennete_min_mois", "nombre", false, false),
    ("licenciement_fraction_1", "millioniemes", false, false),
    ("licenciement_fraction_2", "millioniemes", false, false),
    ("licenciement_palier_annees", "nombre", false, false),
    ("retraite_depart_mois", "millioniemes", false, true),
    (
        "indemnite_rupture_exoneration_max",
        "centimes",
        false,
        false,
    ),
    ("contribution_rupture_taux", "millioniemes", false, false),
];

/// Paramètre de l'employeur connu : (code, unité).
pub const CATALOGUE_EMPLOYEUR: &[(&str, &str)] = &[
    ("taux_at_mp", "millioniemes"),
    ("versement_mobilite_taux", "millioniemes"),
    ("effectif_moyen", "nombre"),
    ("prevoyance_taux_sal", "millioniemes"),
    ("prevoyance_taux_pat", "millioniemes"),
    ("mutuelle_part_pat", "centimes"),
    ("mutuelle_montant_sal", "centimes"),
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn borne(unite: &str) -> i64 {
    match unite {
        "centimes" => 10_000_000_000,
        "millioniemes" => 10_000_000,
        _ => 1_000_000_000,
    }
}

fn controles_communs(
    valeur: i64,
    unite: &str,
    du: NaiveDate,
    au: Option<NaiveDate>,
    source: &str,
    url: Option<&str>,
    cle: &str,
) -> Result<(), EntDbError> {
    if valeur < 0 || valeur > borne(unite) {
        return Err(refus("valeur hors des bornes de son unité"));
    }
    if du < NaiveDate::from_ymd_opt(2000, 1, 1).unwrap() || au.is_some_and(|a| a < du) {
        return Err(refus(
            "dates invalides (début après 2000, fin non antérieure)",
        ));
    }
    let s = source.trim();
    if !(5..=300).contains(&s.chars().count()) || s.chars().any(char::is_control) {
        return Err(refus("source obligatoire (5 à 300 caractères, R-RH52)"));
    }
    if let Some(u) = url {
        if !u.starts_with("https://")
            || u.len() > 250
            || u.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(refus("adresse de source : https seulement"));
        }
    }
    let cle_ok = cle.is_empty()
        || (cle.len() <= 60
            && cle
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && cle.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-')
            }));
    if !cle_ok {
        return Err(refus("clé invalide"));
    }
    Ok(())
}

fn nom_ok(par: &str) -> Result<String, EntDbError> {
    let p = par.trim();
    if !(2..=120).contains(&p.chars().count()) || p.chars().any(char::is_control) {
        return Err(refus("nom de la personne : 2 à 120 caractères"));
    }
    Ok(p.to_string())
}

type Ligne = (
    Uuid,
    String,
    String,
    Option<String>,
    i32,
    i64,
    String,
    NaiveDate,
    Option<NaiveDate>,
    String,
    Option<String>,
    String,
    String,
    Option<String>,
);

const COLONNES_NATIONAL: &str = "id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, valide_par";
const COLONNES_EMPLOYEUR: &str = "id, code, cle, NULL::text, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par::text, valide_par::text";

fn dto(l: Ligne) -> ParametreDto {
    ParametreDto {
        id: l.0,
        code: l.1,
        cle: l.2,
        idcc: l.3,
        version: l.4,
        valeur: l.5,
        unite: l.6,
        du: l.7,
        au: l.8,
        source_texte: l.9,
        source_url: l.10,
        etat: l.11,
        saisi_par: l.12,
        valide_par: l.13,
    }
}

/// Ferme ou remplace les valeurs validées qui chevauchent `[du, au]`, puis laisse l'appelant valider la nouvelle.
/// `portee` : prédicat sur la clé du paramètre (`$2` code, `$3` clé, `$4` idcc ou `''`, `$5`/`$6` établissement, employeur).
async fn faire_place(
    conn: &mut PgConnection,
    table: &str,
    employeur: Option<(Uuid, Uuid)>,
    id: Uuid,
    code: &str,
    cle: &str,
    idcc: &str,
    du: NaiveDate,
    au: Option<NaiveDate>,
) -> Result<(), EntDbError> {
    let predicat = if employeur.is_some() {
        "code = $2 AND cle = $3 AND $4::text = $4::text AND etablissement_id = $5 AND employeur_id = $6"
    } else {
        "code = $2 AND cle = $3 AND COALESCE(idcc, '') = $4"
    };
    let sql = format!(
        "SELECT id, du, au FROM {table} WHERE etat = 'valide' AND id <> $1 AND {predicat} \
         AND daterange(du, au, '[]') && daterange($7, $8, '[]') ORDER BY du FOR UPDATE"
    );
    let mut q = sqlx::query_as::<_, (Uuid, NaiveDate, Option<NaiveDate>)>(&sql)
        .bind(id)
        .bind(code)
        .bind(cle)
        .bind(idcc);
    let (e, em) = employeur.unwrap_or((Uuid::nil(), Uuid::nil()));
    q = if employeur.is_some() {
        q.bind(e).bind(em)
    } else {
        q.bind(Uuid::nil()).bind(Uuid::nil())
    };
    let voisines = q
        .bind(du)
        .bind(au)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    for (oid, odu, oau) in voisines {
        if odu < du {
            // La plus ancienne est fermée la veille ; si elle déborde après la nouvelle, il faudrait la scinder : refusé.
            let deborde = au.is_some_and(|a| oau.is_none_or(|x| x > a));
            if deborde {
                return Err(conflit("la valeur existante déborde de la période : publier une version qui couvre la suite"));
            }
            let fermer = if employeur.is_some() {
                "UPDATE ent_paie_param_employeur SET au = $2 WHERE id = $1"
            } else {
                "UPDATE ent_paie_parametre SET au = $2 WHERE id = $1"
            };
            sqlx::query(fermer)
                .bind(oid)
                .bind(du.pred_opt().unwrap())
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        } else {
            // Rétroactivité : la nouvelle couvre entièrement l'ancienne, qui est remplacée mais reste lisible.
            if au.is_some_and(|a| oau.is_none_or(|x| x > a)) {
                return Err(conflit(
                    "la nouvelle période ne couvre pas entièrement la valeur existante",
                ));
            }
            let remplacer = if employeur.is_some() {
                "UPDATE ent_paie_param_employeur SET etat = 'remplace', remplace_par_id = $2 WHERE id = $1"
            } else {
                "UPDATE ent_paie_parametre SET etat = 'remplace', remplace_par_id = $2 WHERE id = $1"
            };
            sqlx::query(remplacer)
                .bind(oid)
                .bind(id)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
    }
    Ok(())
}

impl PgEnt {
    // ───────────────────────── Plateforme (appels système) ─────────────────────────

    /// RHP-280, RHP-281 (**appel système**) : saisit un paramètre national ou de la convention EPNL. Il ne s'applique qu'une
    /// fois validé par une autre personne.
    pub async fn paie_parametre_saisir(
        &self,
        s: &SaisirParametreBody,
        par: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let par = nom_ok(par)?;
        let Some(&(_, unite, ccn, cle_requise)) = CATALOGUE_NATIONAL.iter().find(|c| c.0 == s.code)
        else {
            return Err(refus("paramètre inconnu du catalogue"));
        };
        if ccn != (s.idcc.as_deref() == Some("3218")) || (!ccn && s.idcc.is_some()) {
            return Err(refus("convention : 3218 pour un paramètre conventionnel, aucune pour une règle nationale"));
        }
        if cle_requise == s.cle.is_empty() {
            return Err(refus(if cle_requise {
                "dimension (clé) obligatoire pour ce paramètre"
            } else {
                "ce paramètre n'a pas de dimension"
            }));
        }
        controles_communs(
            s.valeur,
            unite,
            s.du,
            s.au,
            &s.source_texte,
            s.source_url.as_deref(),
            &s.cle,
        )?;
        let idcc = s.idcc.clone().unwrap_or_default();
        let id = Uuid::new_v4();
        let mut tx = self.pool().begin().await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("paie_parametre:{}:{}:{idcc}", s.code, s.cle))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(version), 0) + 1 FROM ent_paie_parametre WHERE code = $1 AND cle = $2 AND COALESCE(idcc, '') = $3",
        )
        .bind(&s.code)
        .bind(&s.cle)
        .bind(&idcc)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_paie_parametre (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, saisi_par, saisi_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(&s.code)
        .bind(&s.cle)
        .bind(s.idcc.as_deref())
        .bind(v)
        .bind(s.valeur)
        .bind(unite)
        .bind(s.du)
        .bind(s.au)
        .bind(s.source_texte.trim())
        .bind(s.source_url.as_deref())
        .bind(&par)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// **Appel système** : valide une valeur saisie (double validation, R-RH53). Le validateur n'est pas le saisisseur.
    pub async fn paie_parametre_valider(
        &self,
        id: Uuid,
        par: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<ParametreDto, EntDbError> {
        let par = nom_ok(par)?;
        let mut tx = self.pool().begin().await.map_err(db)?;
        let l: Option<(String, String, Option<String>, NaiveDate, Option<NaiveDate>, String, String)> = sqlx::query_as(
            "SELECT code, cle, idcc, du, au, etat, saisi_par FROM ent_paie_parametre WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((code, cle, idcc, du, au, etat, saisi)) = l else {
            return Err(introuvable());
        };
        if etat != "saisi" {
            return Err(conflit("cette valeur est déjà décidée"));
        }
        if saisi.trim().to_lowercase() == par.to_lowercase() {
            return Err(conflit(
                "la validation est faite par une autre personne que la saisie",
            ));
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!(
                "paie_parametre:{code}:{cle}:{}",
                idcc.clone().unwrap_or_default()
            ))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        faire_place(
            &mut tx,
            "ent_paie_parametre",
            None,
            id,
            &code,
            &cle,
            &idcc.clone().unwrap_or_default(),
            du,
            au,
        )
        .await?;
        sqlx::query("UPDATE ent_paie_parametre SET etat = 'valide', valide_par = $2, valide_le = $3 WHERE id = $1")
            .bind(id)
            .bind(&par)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let l: Ligne = sqlx::query_as(&format!(
            "SELECT {COLONNES_NATIONAL} FROM ent_paie_parametre WHERE id = $1"
        ))
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    /// **Appel système** : retire une valeur saisie et pas encore validée.
    pub(crate) async fn paie_parametre_retirer(&self, id: Uuid) -> Result<(), EntDbError> {
        let r = sqlx::query("DELETE FROM ent_paie_parametre WHERE id = $1 AND etat = 'saisi'")
            .bind(id)
            .execute(self.pool())
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("seule une valeur saisie, non validée, se retire"));
        }
        Ok(())
    }

    /// Valeur validée d'un paramètre de plateforme à une date (la version qu'un calcul retient, R-RH51).
    pub(crate) async fn paie_parametre_a_date(
        &self,
        code: &str,
        cle: &str,
        idcc: Option<&str>,
        date: NaiveDate,
    ) -> Result<Option<ParametreDto>, EntDbError> {
        let l: Option<Ligne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_NATIONAL} FROM ent_paie_parametre WHERE etat = 'valide' AND code = $1 AND cle = $2 \
             AND COALESCE(idcc, '') = $3 AND du <= $4 AND (au IS NULL OR au >= $4)"
        ))
        .bind(code)
        .bind(cle)
        .bind(idcc.unwrap_or(""))
        .bind(date)
        .fetch_optional(self.pool())
        .await
        .map_err(db)?;
        Ok(l.map(dto))
    }

    /// Une version précise, par son identifiant (rejeu d'un ancien mois) : valide ou remplacée, jamais seulement saisie.
    #[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // rejeu par le moteur (RH12)
    pub(crate) async fn paie_parametre_version(
        &self,
        id: Uuid,
    ) -> Result<ParametreDto, EntDbError> {
        let l: Option<Ligne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_NATIONAL} FROM ent_paie_parametre WHERE id = $1 AND etat IN ('valide', 'remplace')"
        ))
        .bind(id)
        .fetch_optional(self.pool())
        .await
        .map_err(db)?;
        l.map(dto).ok_or_else(introuvable)
    }

    // ───────────────────────── Lecture par l'établissement (`rh.parametrer`) ─────────────────────────

    /// Valeur de plateforme en vigueur à une date (`rh.parametrer`).
    pub async fn rh_parametre_plateforme_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        code: &str,
        cle: &str,
        date: NaiveDate,
    ) -> Result<Option<ParametreDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let Some(&(_, _, ccn, _)) = CATALOGUE_NATIONAL.iter().find(|c| c.0 == code) else {
            return Err(refus("paramètre inconnu du catalogue"));
        };
        self.paie_parametre_a_date(code, cle, ccn.then_some("3218"), date)
            .await
    }

    /// Valeurs de plateforme **saisies, en attente de validation** (`rh.parametrer`, lecture seule).
    pub async fn rh_parametres_plateforme_en_vigueur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        date: NaiveDate,
    ) -> Result<Vec<ParametreDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let l: Vec<Ligne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_NATIONAL} FROM ent_paie_parametre WHERE etat = 'valide' AND du <= $1 AND (au IS NULL OR au >= $1) \
             ORDER BY code, cle"
        ))
        .bind(date)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(dto).collect())
    }

    // ───────────────────────── Paramètres de l'employeur ─────────────────────────

    /// RHP-282 : saisit un paramètre de l'employeur (`rh.parametrer`) ; il ne s'applique qu'une fois validé par un autre compte.
    pub async fn rh_param_employeur_saisir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &SaisirParamEmployeurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let Some(&(_, unite)) = CATALOGUE_EMPLOYEUR.iter().find(|c| c.0 == s.code) else {
            return Err(refus("paramètre inconnu du catalogue"));
        };
        controles_communs(
            s.valeur,
            unite,
            s.du,
            s.au,
            &s.source_texte,
            s.source_url.as_deref(),
            &s.cle,
        )?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.employeur_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!(
                "paie_param_employeur:{}:{}:{}",
                s.employeur_id, s.code, s.cle
            ))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(version), 0) + 1 FROM ent_paie_param_employeur \
             WHERE etablissement_id = $1 AND employeur_id = $2 AND code = $3 AND cle = $4",
        )
        .bind(etab)
        .bind(s.employeur_id)
        .bind(&s.code)
        .bind(&s.cle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_paie_param_employeur (id, etablissement_id, employeur_id, code, cle, version, valeur, unite, du, au, \
             source_texte, source_url, saisi_par, saisi_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.employeur_id)
        .bind(&s.code)
        .bind(&s.cle)
        .bind(v)
        .bind(s.valeur)
        .bind(unite)
        .bind(s.du)
        .bind(s.au)
        .bind(s.source_texte.trim())
        .bind(s.source_url.as_deref())
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Valide un paramètre de l'employeur : un autre compte que celui qui l'a saisi, détenant `rh.parametrer`.
    pub async fn rh_param_employeur_valider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ParametreDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, String, String, NaiveDate, Option<NaiveDate>, String, Uuid)> = sqlx::query_as(
            "SELECT employeur_id, code, cle, du, au, etat, saisi_par FROM ent_paie_param_employeur \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((employeur, code, cle, du, au, etat, saisi)) = l else {
            return Err(introuvable());
        };
        if etat != "saisi" {
            return Err(conflit("cette valeur est déjà décidée"));
        }
        if crate::individu::meme_individu(&mut tx, etab, saisi, actor).await? {
            return Err(conflit(
                "la validation est faite par une autre personne que la saisie",
            ));
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("paie_param_employeur:{employeur}:{code}:{cle}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        faire_place(
            &mut tx,
            "ent_paie_param_employeur",
            Some((etab, employeur)),
            id,
            &code,
            &cle,
            "",
            du,
            au,
        )
        .await?;
        sqlx::query("UPDATE ent_paie_param_employeur SET etat = 'valide', valide_par = $3, valide_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let l: Ligne = sqlx::query_as(&format!(
            "SELECT {COLONNES_EMPLOYEUR} FROM ent_paie_param_employeur WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    /// Retire un paramètre de l'employeur saisi et non validé (`rh.parametrer`).
    pub async fn rh_param_employeur_retirer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("DELETE FROM ent_paie_param_employeur WHERE etablissement_id = $1 AND id = $2 AND etat = 'saisi'")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("seule une valeur saisie, non validée, se retire"));
        }
        Ok(())
    }

    /// Paramètres d'un employeur : en vigueur à `date` (valeurs validées) ; `None` = toutes les versions, saisies comprises.
    pub async fn rh_params_employeur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur_id: Uuid,
        date: Option<NaiveDate>,
    ) -> Result<Vec<ParametreDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Ligne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_EMPLOYEUR} FROM ent_paie_param_employeur WHERE etablissement_id = $1 AND employeur_id = $2 \
             AND ($3::date IS NULL OR (etat = 'valide' AND du <= $3 AND (au IS NULL OR au >= $3))) ORDER BY code, cle, version"
        ))
        .bind(etab)
        .bind(employeur_id)
        .bind(date)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(dto).collect())
    }

    /// R-RH51 : les versions de tous les référentiels en vigueur à `date` pour un employeur (plateforme puis employeur) ; c'est
    /// ce qu'un calcul garde pour pouvoir être rejoué à l'identique.
    pub async fn rh_versions_referentiels_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<VersionReferentielDto>, EntDbError> {
        let mut v: Vec<VersionReferentielDto> = self
            .rh_parametres_plateforme_en_vigueur_a(etab, actor, role, date)
            .await?
            .into_iter()
            .map(|p| VersionReferentielDto {
                portee: "plateforme".into(),
                code: p.code,
                cle: p.cle,
                parametre_id: p.id,
                version: p.version,
            })
            .collect();
        v.extend(
            self.rh_params_employeur_a(etab, actor, role, employeur_id, Some(date))
                .await?
                .into_iter()
                .map(|p| VersionReferentielDto {
                    portee: "employeur".into(),
                    code: p.code,
                    cle: p.cle,
                    parametre_id: p.id,
                    version: p.version,
                }),
        );
        Ok(v)
    }
}

#[cfg(test)]
mod tests_catalogue_moteur {
    use super::{CATALOGUE_EMPLOYEUR, CATALOGUE_NATIONAL};

    /// Tout code que le moteur (`ent-paie`) lit existe au catalogue, avec la même unité et la même exigence de dimension :
    /// sinon une valeur ne pourrait pas être saisie, ou serait refusée à la lecture du calcul (RH12).
    #[test]
    fn catalogue_couvre_le_moteur() {
        for (code, unite, cles) in ent_paie::codes::NATIONAUX {
            let Some(&(_, u, _, cle_requise)) = CATALOGUE_NATIONAL.iter().find(|c| c.0 == *code)
            else {
                panic!("code national {code} lu par le moteur, absent du catalogue");
            };
            assert_eq!(u, *unite, "unité de {code}");
            assert_eq!(cle_requise, !cles.is_empty(), "dimension de {code}");
        }
        for (code, unite) in ent_paie::codes::EMPLOYEUR {
            let Some(&(_, u)) = CATALOGUE_EMPLOYEUR.iter().find(|c| c.0 == *code) else {
                panic!("code employeur {code} lu par le moteur, absent du catalogue");
            };
            assert_eq!(u, *unite, "unité de {code}");
        }
    }

    #[test]
    fn catalogue_sans_doublon() {
        let mut v: Vec<&str> = CATALOGUE_NATIONAL.iter().map(|c| c.0).collect();
        v.sort_unstable();
        let n = v.len();
        v.dedup();
        assert_eq!(n, v.len());
    }
}
