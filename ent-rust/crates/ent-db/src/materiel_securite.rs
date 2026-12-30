//! Socle 44, lot RM7 (migration 7484) : sécurité des locaux (conception 44 §13). Registre de sécurité d'un établissement
//! recevant du public (CCH R143-44) : travaux, personnel de sécurité, consignes, vérifications et échéances, commission de
//! sécurité, prescriptions et leur levée, exercices ; registre des dangers graves et imminents.
//!
//! - **Droits** : gérer (`agenda.lieux.gerer`) tient et lit le registre ; tout le personnel (`agenda.lieux.lire`) inscrit un
//!   danger grave et imminent et voit / lève les prescriptions dont il est responsable.
//! - **Exercices** : ceux de l'accueil (alerte « exercice » incendie ou évacuation) et de l'internat sont **reçus**, jamais
//!   ressaisis ; les exercices de nuit ne comptent pas dans l'obligation de jour (l'internat suit la sienne, socle 41).
//! - **Rien ne se supprime** : vérifications et visites en ajout seul ; une écriture du registre s'annule avec un motif.
//! - **Rappels** : une notification par échéance et par palier (« proche », « dépassée »), aux gestionnaires et au
//!   responsable d'une prescription ; les textes ne portent aucun nom.
//!
//! Périodicités par défaut (réglables) : règlement de sécurité du 25 juin 1980 (EL 19, EC 15, GZ 30, CH 58, MS 38, MS 73,
//! DF 10, GC 22, AS 9), arrêté du 21 décembre 1993 (portes automatiques, au moins semestriel) ; visites de la commission :
//! article GE 4, type R. Exercices : premier dans le mois qui suit la rentrée (article R 33) ; nombre par an réglable.

use chrono::{DateTime, Duration, Months, NaiveDate, Utc};
use ent_auth::{Action, Portee};
use ent_types::materiel_securite::*;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{interdit, texte, texte_opt, tx};

pub const KIND_ECHEANCE: &str = "securite_locaux.echeance";

/// Type de vérification : code, libellé, périodicité par défaut (mois), organisme agréé requis.
pub const TYPES_CONTROLE: [(&str, &str, i32, bool); 15] = [
    (
        "extincteurs",
        "Extincteurs et robinets d'incendie",
        12,
        false,
    ),
    (
        "alarme_ssi",
        "Alarme et système de sécurité incendie (entretien annuel)",
        12,
        false,
    ),
    (
        "ssi_triennale",
        "Système de sécurité incendie A ou B (vérification triennale)",
        36,
        true,
    ),
    ("desenfumage", "Désenfumage", 12, false),
    ("electricite", "Installations électriques", 12, false),
    ("eclairage_securite", "Éclairage de sécurité", 12, false),
    ("gaz", "Installations de gaz", 12, false),
    (
        "chauffage_ventilation",
        "Chauffage et ventilation",
        12,
        false,
    ),
    (
        "cuisson_hottes",
        "Appareils de cuisson et hottes",
        12,
        false,
    ),
    (
        "ascenseur",
        "Ascenseur (vérification quinquennale)",
        60,
        true,
    ),
    (
        "portes_automatiques",
        "Portes et portails automatiques",
        6,
        false,
    ),
    (
        "equipements_sportifs",
        "Équipements sportifs (buts, agrès)",
        12,
        false,
    ),
    ("aires_jeux", "Aires de jeux", 12, false),
    ("vehicule", "Véhicule de l'établissement", 12, false),
    ("autre", "Autre vérification", 12, false),
];

/// Règles pures.
pub mod regles {
    use super::*;

    /// Périodicité des visites de la commission (mois), type R, article GE 4. `None` : pas de périodicité connue
    /// (catégorie non renseignée ou 5e catégorie : à saisir d'après le procès-verbal).
    pub fn commission_mois(categorie: Option<i16>, hebergement: bool) -> Option<i32> {
        let ans = match (categorie?, hebergement) {
            (1, _) => 2,
            (2, true) => 2,
            (2, false) => 3,
            (3, true) => 3,
            (3, false) => 3,
            (4, true) => 3,
            (4, false) => 5,
            _ => return None,
        };
        Some(ans * 12)
    }

    pub fn plus_mois(d: NaiveDate, mois: i32) -> NaiveDate {
        d.checked_add_months(Months::new(mois.max(0) as u32))
            .unwrap_or(d)
    }

    /// `depasse`, `proche` (dans les `rappel` jours) ou `a_jour`.
    pub fn etat_echeance(echeance: NaiveDate, jour: NaiveDate, rappel: i32) -> &'static str {
        if echeance < jour {
            "depasse"
        } else if echeance <= jour + Duration::days(rappel as i64) {
            "proche"
        } else {
            "a_jour"
        }
    }
}

const REGLAGE_DEFAUT: SecuReglageDto = SecuReglageDto {
    categorie_erp: None,
    hebergement: false,
    commission_mois: None,
    exercices_par_an: 3,
    rappel_jours: 30,
};

#[derive(FromRow)]
struct LigneControle {
    id: Uuid,
    type_controle: String,
    libelle: String,
    batiment_id: Option<Uuid>,
    batiment_libelle: Option<String>,
    periodicite_mois: i32,
    organisme_requis: bool,
    commandee_par: String,
    derniere_le: Option<NaiveDate>,
    prochaine_le: NaiveDate,
    suivi: Option<String>,
    suivi_le: Option<NaiveDate>,
    actif: bool,
    version: i32,
}

impl LigneControle {
    fn vers(self, jour: NaiveDate, rappel: i32) -> SecuControleDto {
        let etat = if self.actif {
            regles::etat_echeance(self.prochaine_le, jour, rappel)
        } else {
            "a_jour"
        };
        SecuControleDto {
            id: self.id,
            type_controle: self.type_controle,
            libelle: self.libelle,
            batiment_id: self.batiment_id,
            batiment_libelle: self.batiment_libelle,
            periodicite_mois: self.periodicite_mois,
            organisme_requis: self.organisme_requis,
            commandee_par: self.commandee_par,
            derniere_le: self.derniere_le,
            prochaine_le: self.prochaine_le,
            suivi: self.suivi,
            suivi_le: self.suivi_le,
            actif: self.actif,
            version: self.version,
            etat: etat.to_string(),
        }
    }
}

const SELECT_CONTROLE: &str = "SELECT c.id, c.type_controle, c.libelle, c.batiment_id, b.libelle AS batiment_libelle, \
    c.periodicite_mois, c.organisme_requis, c.commandee_par, c.derniere_le, c.prochaine_le, c.suivi, c.suivi_le, c.actif, c.version \
    FROM ent_materiel_securite_controle c \
    LEFT JOIN ent_batiment b ON b.etablissement_id = c.etablissement_id AND b.id = c.batiment_id";

#[derive(FromRow)]
struct LignePrescription {
    id: Uuid,
    verification_id: Option<Uuid>,
    commission_id: Option<Uuid>,
    origine: Option<String>,
    libelle: String,
    responsable_user_id: Uuid,
    responsable_nom: String,
    echeance: NaiveDate,
    levee_le: Option<NaiveDate>,
    justificatif: Option<String>,
}

const SELECT_PRESCRIPTION: &str = "SELECT p.id, p.verification_id, p.commission_id, \
    COALESCE((SELECT c.libelle || ' (' || to_char(v.realisee_le, 'DD/MM/YYYY') || ')' FROM ent_materiel_securite_passage v \
                JOIN ent_materiel_securite_controle c ON c.etablissement_id = v.etablissement_id AND c.id = v.controle_id \
               WHERE v.etablissement_id = p.etablissement_id AND v.id = p.verification_id), \
             (SELECT 'Commission de sécurité du ' || to_char(k.passee_le, 'DD/MM/YYYY') FROM ent_materiel_securite_commission k \
               WHERE k.etablissement_id = p.etablissement_id AND k.id = p.commission_id)) AS origine, \
    p.libelle, p.responsable_user_id, \
    COALESCE((SELECT u.display_name FROM ent_user u WHERE u.id = p.responsable_user_id), 'Compte sans nom') AS responsable_nom, \
    p.echeance, p.levee_le, p.justificatif \
    FROM ent_materiel_securite_prescription p";

fn prescription(l: LignePrescription, jour: NaiveDate, moi: Uuid) -> SecuPrescriptionDto {
    SecuPrescriptionDto {
        en_retard: l.levee_le.is_none() && l.echeance < jour,
        mienne: l.responsable_user_id == moi,
        id: l.id,
        verification_id: l.verification_id,
        commission_id: l.commission_id,
        origine: l.origine,
        libelle: l.libelle,
        responsable_user_id: l.responsable_user_id,
        responsable_nom: l.responsable_nom,
        echeance: l.echeance,
        levee_le: l.levee_le,
        justificatif: l.justificatif,
    }
}

async fn jour_etab(c: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(c)
        .await
        .map_err(db)
}

async fn reglage_tx(c: &mut PgConnection, etab: Uuid) -> Result<SecuReglageDto, EntDbError> {
    let l: Option<(Option<i16>, bool, Option<i32>, i32, i32)> = sqlx::query_as(
        "SELECT categorie_erp, hebergement, commission_mois, exercices_par_an, rappel_jours \
           FROM ent_materiel_securite_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(l.map_or(
        REGLAGE_DEFAUT,
        |(categorie_erp, hebergement, commission_mois, exercices_par_an, rappel_jours)| {
            SecuReglageDto {
                categorie_erp,
                hebergement,
                commission_mois,
                exercices_par_an,
                rappel_jours,
            }
        },
    ))
}

async fn controles_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    rappel: i32,
) -> Result<Vec<SecuControleDto>, EntDbError> {
    let l = sqlx::query_as::<_, LigneControle>(&format!(
        "{SELECT_CONTROLE} WHERE c.etablissement_id = $1 ORDER BY c.actif DESC, c.prochaine_le, c.libelle LIMIT 1000"
    ))
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|x| x.vers(jour, rappel)).collect())
}

async fn controle_tx(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    jour: NaiveDate,
    rappel: i32,
) -> Result<SecuControleDto, EntDbError> {
    sqlx::query_as::<_, LigneControle>(&format!(
        "{SELECT_CONTROLE} WHERE c.etablissement_id = $1 AND c.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .map(|x| x.vers(jour, rappel))
    .ok_or_else(introuvable)
}

async fn verifications_tx(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<SecuVerificationDto>, EntDbError> {
    let l: Vec<(Uuid, Uuid, String, NaiveDate, Option<String>, String, Option<String>, NaiveDate)> = sqlx::query_as(
        "SELECT v.id, v.controle_id, c.libelle, v.realisee_le, v.organisme, v.resultat, v.rapport_ref, v.prochaine_le \
           FROM ent_materiel_securite_passage v \
           JOIN ent_materiel_securite_controle c ON c.etablissement_id = v.etablissement_id AND c.id = v.controle_id \
          WHERE v.etablissement_id = $1 ORDER BY v.realisee_le DESC, v.saisie_le DESC LIMIT 2000",
    )
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(
                id,
                controle_id,
                controle_libelle,
                realisee_le,
                organisme,
                resultat,
                rapport_ref,
                prochaine_le,
            )| {
                SecuVerificationDto {
                    id,
                    controle_id,
                    controle_libelle,
                    realisee_le,
                    organisme,
                    resultat,
                    rapport_ref,
                    prochaine_le,
                }
            },
        )
        .collect())
}

async fn commissions_tx(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<SecuCommissionDto>, EntDbError> {
    let l: Vec<(Uuid, NaiveDate, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, passee_le, type_visite, avis, pv_ref FROM ent_materiel_securite_commission \
          WHERE etablissement_id = $1 ORDER BY passee_le DESC, saisie_le DESC LIMIT 200",
    )
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, passee_le, type_visite, avis, pv_ref)| SecuCommissionDto {
                id,
                passee_le,
                type_visite,
                avis,
                pv_ref,
            },
        )
        .collect())
}

async fn prescriptions_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    moi: Uuid,
    miennes: bool,
) -> Result<Vec<SecuPrescriptionDto>, EntDbError> {
    let l = sqlx::query_as::<_, LignePrescription>(&format!(
        "{SELECT_PRESCRIPTION} WHERE p.etablissement_id = $1 AND (NOT $2 OR p.responsable_user_id = $3) \
          ORDER BY (p.levee_le IS NOT NULL), p.echeance, p.cree_le LIMIT 1000"
    ))
    .bind(etab)
    .bind(miennes)
    .bind(moi)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|x| prescription(x, jour, moi)).collect())
}

async fn entrees_tx(c: &mut PgConnection, etab: Uuid) -> Result<Vec<SecuEntreeDto>, EntDbError> {
    let l: Vec<(Uuid, String, NaiveDate, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, rubrique, date_fait, libelle, detail, entreprise, motif_annulation FROM ent_materiel_securite_registre \
          WHERE etablissement_id = $1 ORDER BY rubrique, date_fait DESC, saisi_le DESC LIMIT 2000",
    )
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, rubrique, date, libelle, detail, entreprise, motif_annulation)| SecuEntreeDto {
                id,
                rubrique,
                date,
                libelle,
                detail,
                entreprise,
                motif_annulation,
            },
        )
        .collect())
}

/// Exercices du registre, de l'accueil (socle 14) et de l'internat (socle 41), les plus récents d'abord.
async fn exercices_tx(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<SecuExerciceDto>, EntDbError> {
    let l: Vec<(NaiveDate, String, String, bool)> = sqlx::query_as(
        "SELECT r.date_fait, 'registre', r.libelle, false FROM ent_materiel_securite_registre r \
          WHERE r.etablissement_id = $1 AND r.rubrique = 'exercice' AND r.annule_le IS NULL \
         UNION ALL \
         SELECT ent_aujourdhui_etab($1, a.declenchee_le), 'alerte', \
                CASE a.kind WHEN 'incendie' THEN 'Exercice incendie' ELSE 'Exercice d''évacuation' END, false \
           FROM ent_accueil_alerte a \
          WHERE a.etablissement_id = $1 AND a.exercice AND a.kind IN ('incendie', 'evacuation') \
         UNION ALL \
         SELECT ent_aujourdhui_etab($1, x.a), 'internat', \
                'Évacuation à l''internat' || COALESCE(' (' || b.libelle || ')', ''), x.de_nuit \
           FROM ent_internat_exercice x \
           LEFT JOIN ent_batiment b ON b.etablissement_id = x.etablissement_id AND b.id = x.batiment_id \
          WHERE x.etablissement_id = $1 AND x.type = 'evacuation' \
            AND NOT EXISTS (SELECT 1 FROM ent_internat_exercice r WHERE r.etablissement_id = x.etablissement_id AND r.remplace_id = x.id) \
          ORDER BY 1 DESC LIMIT 1000",
    )
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(date, origine, libelle, de_nuit)| SecuExerciceDto {
            date,
            origine,
            libelle,
            de_nuit,
        })
        .collect())
}

/// Année scolaire du jour : identifiant, rentrée, fin.
async fn annee_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Option<(Uuid, NaiveDate, NaiveDate)>, EntDbError> {
    sqlx::query_as(
        "SELECT id, date_debut, date_fin FROM ent_annee_scolaire \
          WHERE etablissement_id = $1 AND date_debut <= $2 AND date_fin >= $2 ORDER BY courante DESC, date_debut DESC, id LIMIT 1",
    )
    .bind(etab)
    .bind(jour)
    .fetch_optional(c)
    .await
    .map_err(db)
}

fn obligation(
    ex: &[SecuExerciceDto],
    rentree: NaiveDate,
    fin: NaiveDate,
    jour: NaiveDate,
    attendus: i32,
) -> SecuObligationExercicesDto {
    // Jours distincts : une évacuation saisie au registre et déclenchée à l'accueil le même jour n'en fait qu'une.
    let jours: std::collections::BTreeSet<NaiveDate> = ex
        .iter()
        .filter(|e| !e.de_nuit && e.date >= rentree && e.date <= fin && e.date <= jour)
        .map(|e| e.date)
        .collect();
    let echeance_premier = regles::plus_mois(rentree, 1);
    let premier_mois = if jours.iter().any(|d| *d <= echeance_premier) {
        "fait"
    } else if jour > echeance_premier {
        "en_retard"
    } else {
        "a_faire"
    };
    SecuObligationExercicesDto {
        premier_mois: premier_mois.to_string(),
        echeance_premier,
        faits: jours.len() as i32,
        attendus,
        fin_annee: fin,
    }
}

/// Dernière visite périodique ou de réception, avis de la dernière visite, prochaine visite attendue.
async fn commission_etat_tx(
    c: &mut PgConnection,
    etab: Uuid,
    r: &SecuReglageDto,
) -> Result<(Option<NaiveDate>, Option<String>, Option<NaiveDate>), EntDbError> {
    let (derniere, avis, periodique): (Option<NaiveDate>, Option<String>, Option<NaiveDate>) = sqlx::query_as(
        "SELECT max(passee_le), \
                (SELECT avis FROM ent_materiel_securite_commission WHERE etablissement_id = $1 ORDER BY passee_le DESC, saisie_le DESC LIMIT 1), \
                max(passee_le) FILTER (WHERE type_visite IN ('periodique', 'reception')) \
           FROM ent_materiel_securite_commission WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(c)
    .await
    .map_err(db)?;
    let mois = r
        .commission_mois
        .or_else(|| regles::commission_mois(r.categorie_erp, r.hebergement));
    let prochaine = periodique.zip(mois).map(|(d, m)| regles::plus_mois(d, m));
    Ok((derniere, avis, prochaine))
}

async fn tableau_tx(c: &mut PgConnection, etab: Uuid) -> Result<SecuTableauDto, EntDbError> {
    let jour = jour_etab(c, etab).await?;
    let reglage = reglage_tx(c, etab).await?;
    let (depasses, proches, ouvertes, retard, dgi): (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT \
           (SELECT count(*) FROM ent_materiel_securite_controle WHERE etablissement_id = $1 AND actif AND prochaine_le < $2), \
           (SELECT count(*) FROM ent_materiel_securite_controle WHERE etablissement_id = $1 AND actif AND prochaine_le >= $2 AND prochaine_le <= $2 + $3), \
           (SELECT count(*) FROM ent_materiel_securite_prescription WHERE etablissement_id = $1 AND levee_le IS NULL), \
           (SELECT count(*) FROM ent_materiel_securite_prescription WHERE etablissement_id = $1 AND levee_le IS NULL AND echeance < $2), \
           (SELECT count(*) FROM ent_materiel_securite_dgi WHERE etablissement_id = $1 AND clos_le IS NULL)",
    )
    .bind(etab)
    .bind(jour)
    .bind(reglage.rappel_jours)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let (commission_derniere, commission_avis, commission_prochaine) =
        commission_etat_tx(c, etab, &reglage).await?;
    let exercices = match annee_tx(c, etab, jour).await? {
        Some((_, rentree, fin)) => {
            let ex = exercices_tx(c, etab).await?;
            Some(obligation(
                &ex,
                rentree,
                fin,
                jour,
                reglage.exercices_par_an,
            ))
        }
        None => None,
    };
    Ok(SecuTableauDto {
        reglage,
        controles_depasses: depasses,
        controles_proches: proches,
        prescriptions_ouvertes: ouvertes,
        prescriptions_en_retard: retard,
        commission_derniere,
        commission_avis,
        commission_prochaine,
        exercices,
        dgi_ouverts: dgi,
    })
}

impl PgEnt {
    pub async fn securite_tableau(&self, a: &Acteur<'_>) -> Result<SecuTableauDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let v = tableau_tx(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn securite_regler(
        &self,
        a: &Acteur<'_>,
        s: SecuReglageDto,
    ) -> Result<SecuReglageDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if s.categorie_erp.is_some_and(|c| !(1..=5).contains(&c))
            || s.commission_mois.is_some_and(|m| !(6..=120).contains(&m))
            || !(2..=12).contains(&s.exercices_par_an)
            || !(7..=180).contains(&s.rappel_jours)
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_securite_reglage (etablissement_id, categorie_erp, hebergement, commission_mois, exercices_par_an, rappel_jours, modifie_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (etablissement_id) DO UPDATE SET categorie_erp = EXCLUDED.categorie_erp, \
             hebergement = EXCLUDED.hebergement, commission_mois = EXCLUDED.commission_mois, exercices_par_an = EXCLUDED.exercices_par_an, \
             rappel_jours = EXCLUDED.rappel_jours, modifie_par_user_id = EXCLUDED.modifie_par_user_id, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(s.categorie_erp)
        .bind(s.hebergement)
        .bind(s.commission_mois)
        .bind(s.exercices_par_an)
        .bind(s.rappel_jours)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(s)
    }

    pub async fn securite_controles(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SecuControleDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let jour = jour_etab(&mut t, a.etablissement_id).await?;
        let r = reglage_tx(&mut t, a.etablissement_id).await?;
        let l = controles_tx(&mut t, a.etablissement_id, jour, r.rappel_jours).await?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn securite_controle_creer(
        &self,
        a: &Acteur<'_>,
        s: SecuControleSaisieDto,
    ) -> Result<SecuControleDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let (_, _, mois_defaut, organisme_defaut) = *TYPES_CONTROLE
            .iter()
            .find(|t| t.0 == s.type_controle)
            .ok_or_else(invalide)?;
        let libelle = texte(&s.libelle, 160)?;
        let mois = s.periodicite_mois.unwrap_or(mois_defaut);
        if !(1..=120).contains(&mois)
            || !["etablissement", "collectivite", "organisme_gestion"]
                .contains(&s.commandee_par.as_str())
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let jour = jour_etab(&mut t, a.etablissement_id).await?;
        if s.derniere_le.is_some_and(|d| d > jour) {
            return Err(invalide());
        }
        if let Some(b) = s.batiment_id {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_batiment WHERE etablissement_id = $1 AND id = $2)")
                .bind(a.etablissement_id)
                .bind(b)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
        }
        // Sans date connue : à faire dès maintenant.
        let prochaine = s
            .prochaine_le
            .or_else(|| s.derniere_le.map(|d| regles::plus_mois(d, mois)))
            .unwrap_or(jour);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_materiel_securite_controle (id, etablissement_id, type_controle, libelle, batiment_id, periodicite_mois, \
             organisme_requis, commandee_par, derniere_le, prochaine_le, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(&s.type_controle)
        .bind(&libelle)
        .bind(s.batiment_id)
        .bind(mois)
        .bind(s.organisme_requis.unwrap_or(organisme_defaut))
        .bind(&s.commandee_par)
        .bind(s.derniere_le)
        .bind(prochaine)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let r = reglage_tx(&mut t, a.etablissement_id).await?;
        let v = controle_tx(&mut t, a.etablissement_id, id, jour, r.rappel_jours).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Périodicité, échéance, commanditaire, action en cours (commande, relance) et mise hors service.
    pub async fn securite_controle_modifier(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: SecuControleModifDto,
    ) -> Result<SecuControleDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let suivi = texte_opt(s.suivi.as_deref(), 500)?;
        if !(1..=120).contains(&s.periodicite_mois)
            || !["etablissement", "collectivite", "organisme_gestion"]
                .contains(&s.commandee_par.as_str())
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let jour = jour_etab(&mut t, a.etablissement_id).await?;
        let r = reglage_tx(&mut t, a.etablissement_id).await?;
        controle_tx(&mut t, a.etablissement_id, id, jour, r.rappel_jours).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_securite_controle SET periodicite_mois = $4, prochaine_le = $5, commandee_par = $6, \
             suivi_le = CASE WHEN $7::text IS NULL THEN NULL WHEN suivi IS DISTINCT FROM $7 THEN $9 ELSE suivi_le END, \
             suivi = $7, actif = $8, version = version + 1 WHERE etablissement_id = $1 AND id = $2 AND version = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(s.version)
        .bind(s.periodicite_mois)
        .bind(s.prochaine_le)
        .bind(&s.commandee_par)
        .bind(&suivi)
        .bind(s.actif)
        .bind(jour)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        let v = controle_tx(&mut t, a.etablissement_id, id, jour, r.rappel_jours).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre une vérification faite ; l'échéance suivante est recalculée si c'est la plus récente.
    pub async fn securite_verifier(
        &self,
        a: &Acteur<'_>,
        controle_id: Uuid,
        s: SecuVerificationSaisieDto,
    ) -> Result<SecuVerificationDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !["conforme", "observations", "non_conforme"].contains(&s.resultat.as_str()) {
            return Err(invalide());
        }
        let organisme = texte_opt(s.organisme.as_deref(), 160)?;
        let rapport = texte_opt(s.rapport_ref.as_deref(), 200)?;
        let mut t = tx(self, a).await?;
        let jour = jour_etab(&mut t, a.etablissement_id).await?;
        let (libelle, mois, requis, derniere): (String, i32, bool, Option<NaiveDate>) = sqlx::query_as(
            "SELECT libelle, periodicite_mois, organisme_requis, derniere_le FROM ent_materiel_securite_controle \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(controle_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if s.realisee_le > jour || (requis && organisme.is_none()) {
            return Err(invalide());
        }
        let prochaine = regles::plus_mois(s.realisee_le, mois);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_materiel_securite_passage (id, etablissement_id, controle_id, realisee_le, organisme, resultat, \
             rapport_ref, prochaine_le, saisie_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(controle_id)
        .bind(s.realisee_le)
        .bind(&organisme)
        .bind(&s.resultat)
        .bind(&rapport)
        .bind(prochaine)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        if derniere.is_none_or(|d| s.realisee_le >= d) {
            sqlx::query(
                "UPDATE ent_materiel_securite_controle SET derniere_le = $3, prochaine_le = $4, suivi = NULL, suivi_le = NULL, \
                 version = version + 1 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(controle_id)
            .bind(s.realisee_le)
            .bind(prochaine)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        }
        t.commit().await.map_err(db)?;
        Ok(SecuVerificationDto {
            id,
            controle_id,
            controle_libelle: libelle,
            realisee_le: s.realisee_le,
            organisme,
            resultat: s.resultat,
            rapport_ref: rapport,
            prochaine_le: prochaine,
        })
    }

    pub async fn securite_verifications(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SecuVerificationDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = verifications_tx(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn securite_commissions(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SecuCommissionDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = commissions_tx(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn securite_commission_creer(
        &self,
        a: &Acteur<'_>,
        s: SecuCommissionSaisieDto,
    ) -> Result<SecuCommissionDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !["periodique", "inopinee", "reception"].contains(&s.type_visite.as_str())
            || !["favorable", "defavorable"].contains(&s.avis.as_str())
        {
            return Err(invalide());
        }
        let pv = texte_opt(s.pv_ref.as_deref(), 200)?;
        let mut t = tx(self, a).await?;
        if s.passee_le > jour_etab(&mut t, a.etablissement_id).await? {
            return Err(invalide());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_materiel_securite_commission (id, etablissement_id, passee_le, type_visite, avis, pv_ref, saisie_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(s.passee_le)
        .bind(&s.type_visite)
        .bind(&s.avis)
        .bind(&pv)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(SecuCommissionDto {
            id,
            passee_le: s.passee_le,
            type_visite: s.type_visite,
            avis: s.avis,
            pv_ref: pv,
        })
    }

    /// Toutes les prescriptions pour un gestionnaire ; les siennes pour les autres personnels.
    pub async fn securite_prescriptions(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SecuPrescriptionDto>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let jour = jour_etab(&mut t, a.etablissement_id).await?;
        let l = prescriptions_tx(&mut t, a.etablissement_id, jour, a.user_id, !gerer).await?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn securite_prescription_creer(
        &self,
        a: &Acteur<'_>,
        s: SecuPrescriptionSaisieDto,
    ) -> Result<SecuPrescriptionDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let libelle = texte(&s.libelle, 500)?;
        if s.verification_id.is_some() && s.commission_id.is_some() {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let personnel: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve') \
              AND COALESCE(etat, 'ouvert') = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)))",
        )
        .bind(a.etablissement_id)
        .bind(s.responsable_user_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if !personnel {
            return Err(invalide());
        }
        for (table, id) in [
            ("ent_materiel_securite_passage", s.verification_id),
            ("ent_materiel_securite_commission", s.commission_id),
        ] {
            if let Some(id) = id {
                let existe: bool = sqlx::query_scalar(&format!(
                    "SELECT EXISTS (SELECT 1 FROM {table} WHERE etablissement_id = $1 AND id = $2)"
                ))
                .bind(a.etablissement_id)
                .bind(id)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
                if !existe {
                    return Err(introuvable());
                }
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_materiel_securite_prescription (id, etablissement_id, verification_id, commission_id, libelle, \
             responsable_user_id, echeance, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(s.verification_id)
        .bind(s.commission_id)
        .bind(&libelle)
        .bind(s.responsable_user_id)
        .bind(s.echeance)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let jour = jour_etab(&mut t, a.etablissement_id).await?;
        let l = sqlx::query_as::<_, LignePrescription>(&format!(
            "{SELECT_PRESCRIPTION} WHERE p.etablissement_id = $1 AND p.id = $2"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(prescription(l, jour, a.user_id))
    }

    /// Lève une prescription, justificatif à l'appui : un gestionnaire ou le responsable désigné.
    pub async fn securite_prescription_lever(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: SecuLeveeDto,
    ) -> Result<SecuPrescriptionDto, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let justificatif = texte(&s.justificatif, 500)?;
        let mut t = tx(self, a).await?;
        let (responsable, levee): (Uuid, Option<NaiveDate>) = sqlx::query_as(
            "SELECT responsable_user_id, levee_le FROM ent_materiel_securite_prescription \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !gerer && responsable != a.user_id {
            return Err(interdit());
        }
        if levee.is_some() {
            return Err(conflit());
        }
        let jour = jour_etab(&mut t, a.etablissement_id).await?;
        sqlx::query(
            "UPDATE ent_materiel_securite_prescription SET levee_le = $3, levee_par_user_id = $4, justificatif = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(jour)
        .bind(a.user_id)
        .bind(&justificatif)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let l = sqlx::query_as::<_, LignePrescription>(&format!(
            "{SELECT_PRESCRIPTION} WHERE p.etablissement_id = $1 AND p.id = $2"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(prescription(l, jour, a.user_id))
    }

    pub async fn securite_entree_creer(
        &self,
        a: &Acteur<'_>,
        s: SecuEntreeSaisieDto,
    ) -> Result<SecuEntreeDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !["travaux", "personnel_securite", "consignes", "exercice"]
            .contains(&s.rubrique.as_str())
        {
            return Err(invalide());
        }
        let libelle = texte(&s.libelle, 200)?;
        let detail = texte_opt(s.detail.as_deref(), 2000)?;
        let entreprise = texte_opt(s.entreprise.as_deref(), 200)?;
        // R143-44 : les travaux disent quelles entreprises les ont faits.
        if s.rubrique == "travaux" && entreprise.is_none() {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        if s.rubrique == "exercice" && s.date > jour_etab(&mut t, a.etablissement_id).await? {
            return Err(invalide());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_materiel_securite_registre (id, etablissement_id, rubrique, date_fait, libelle, detail, entreprise, saisi_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(&s.rubrique)
        .bind(s.date)
        .bind(&libelle)
        .bind(&detail)
        .bind(&entreprise)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(SecuEntreeDto {
            id,
            rubrique: s.rubrique,
            date: s.date,
            libelle,
            detail,
            entreprise,
            motif_annulation: None,
        })
    }

    /// Une écriture erronée s'annule avec un motif ; elle reste lisible.
    pub async fn securite_entree_annuler(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: SecuAnnulationDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let motif = texte(&s.motif, 300)?;
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_securite_registre SET annule_le = now(), annule_par_user_id = $3, motif_annulation = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(a.user_id)
        .bind(&motif)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le registre complet, pour l'impression avant la commission de sécurité.
    pub async fn securite_registre(&self, a: &Acteur<'_>) -> Result<SecuRegistreDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let etab = a.etablissement_id;
        let edite_le = jour_etab(&mut t, etab).await?;
        let tableau = tableau_tx(&mut t, etab).await?;
        let rappel = tableau.reglage.rappel_jours;
        let v = SecuRegistreDto {
            edite_le,
            entrees: entrees_tx(&mut t, etab).await?,
            controles: controles_tx(&mut t, etab, edite_le, rappel).await?,
            verifications: verifications_tx(&mut t, etab).await?,
            commissions: commissions_tx(&mut t, etab).await?,
            prescriptions: prescriptions_tx(&mut t, etab, edite_le, a.user_id, false).await?,
            exercices: exercices_tx(&mut t, etab).await?,
            tableau,
        };
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Les personnels à qui confier une prescription.
    pub async fn securite_responsables(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SecuPersonneDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT m.user_id, COALESCE(u.display_name, 'Compte sans nom') AS nom FROM ent_membership m \
               JOIN ent_user u ON u.id = m.user_id \
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND COALESCE(m.etat, 'ouvert') = 'ouvert' \
              ORDER BY nom LIMIT 1000",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(user_id, nom)| SecuPersonneDto { user_id, nom })
            .collect())
    }

    /// Inscrit un danger grave et imminent (tout le personnel). Ne remplace pas la procédure d'alerte et de retrait.
    /// Les gestionnaires sont prévenus aussitôt.
    pub async fn securite_dgi_signaler(
        &self,
        a: &Acteur<'_>,
        s: SecuDgiSaisieDto,
    ) -> Result<SecuDgiDto, EntDbError> {
        self.materiel_signaler(a).await?;
        let lieu = texte(&s.lieu, 160)?;
        let description = texte(&s.description, 1000)?;
        let mut t = tx(self, a).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext('secu_dgi:' || $1::text))")
            .bind(a.etablissement_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let id = Uuid::new_v4();
        let (numero, signale_le, nom): (i32, DateTime<Utc>, String) = sqlx::query_as(
            "INSERT INTO ent_materiel_securite_dgi (id, etablissement_id, numero, lieu, description, signale_par_user_id) \
             VALUES ($1,$2,(SELECT COALESCE(max(numero), 0) + 1 FROM ent_materiel_securite_dgi WHERE etablissement_id = $2),$3,$4,$5) \
             RETURNING numero, signale_le, COALESCE((SELECT display_name FROM ent_user WHERE id = $5), 'Compte sans nom')",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(&lieu)
        .bind(&description)
        .bind(a.user_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let jour = jour_etab(&mut t, a.etablissement_id).await?;
        let gestionnaires = self
            .securite_gestionnaires(&mut t, a.etablissement_id, jour)
            .await?;
        notifier_comptes(
            &mut t,
            &Avis {
                etablissement_id: a.etablissement_id,
                kind: "securite_locaux.dgi",
                titre: "Danger grave et imminent signalé",
                corps: "Un danger grave et imminent vient d'être inscrit au registre : ouvrez la sécurité des locaux sans attendre.",
                eleve_id: None,
                objet_id: id,
                cle: format!("secu:dgi:{id}"),
            },
            &gestionnaires,
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(SecuDgiDto {
            id,
            numero,
            signale_le,
            lieu,
            description,
            signale_par_nom: nom,
            mesures: None,
            clos_le: None,
        })
    }

    /// Le registre des dangers graves et imminents (accès restreint aux gestionnaires).
    pub async fn securite_dgi(&self, a: &Acteur<'_>) -> Result<Vec<SecuDgiDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        crate::materiel_pilotage::materiel_pilotage_tracer(&mut t, a, "dgi", None, None).await?;
        let l: Vec<(Uuid, i32, DateTime<Utc>, String, String, String, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT d.id, d.numero, d.signale_le, d.lieu, d.description, \
                    COALESCE((SELECT u.display_name FROM ent_user u WHERE u.id = d.signale_par_user_id), 'Compte sans nom'), \
                    d.mesures, d.clos_le \
               FROM ent_materiel_securite_dgi d WHERE d.etablissement_id = $1 ORDER BY d.numero DESC LIMIT 500",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, numero, signale_le, lieu, description, signale_par_nom, mesures, clos_le)| {
                    SecuDgiDto {
                        id,
                        numero,
                        signale_le,
                        lieu,
                        description,
                        signale_par_nom,
                        mesures,
                        clos_le,
                    }
                },
            )
            .collect())
    }

    /// Mesures prises et clôture d'un danger (un danger clos ne se modifie plus).
    pub async fn securite_dgi_suivre(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: SecuDgiSuiviDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let mesures = texte(&s.mesures, 2000)?;
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_securite_dgi SET mesures = $3, \
                    clos_le = CASE WHEN $4 THEN now() END, clos_par_user_id = CASE WHEN $4 THEN $5 END \
              WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&mesures)
        .bind(s.clore)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Comptes du personnel qui portent le droit de gérer les lieux sur tout l'établissement.
    async fn securite_gestionnaires(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let membres: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT m.user_id, m.role FROM ent_membership m WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') \
                AND COALESCE(m.etat, 'ouvert') = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= $2)",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (u, role) in membres {
            let droits = self.droits_effectifs_conn(&mut *c, etab, u, &role).await?;
            if droits
                .iter()
                .any(|d| d.action == Action::AgendaLieuxGerer && d.portee == Portee::Etablissement)
            {
                out.push(u);
            }
        }
        Ok(out)
    }

    /// Rappels d'un établissement au jour donné. Idempotent : une notification par échéance et par palier.
    /// Rend le nombre d'échéances signalées (déjà signalées comprises).
    pub(crate) async fn securite_rappels_a(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut t = crate::tenant_tx::TenantTx::begin(self.pool(), etab)
            .await
            .map_err(db)?;
        let r = reglage_tx(&mut t, etab).await?;
        let limite = jour + Duration::days(r.rappel_jours as i64);
        // (clé, objet, texte, responsable)
        let mut avis: Vec<(String, Uuid, String, Option<Uuid>)> = Vec::new();
        let palier = |d: NaiveDate| if d < jour { "depasse" } else { "proche" };
        let phrase = |d: NaiveDate, quoi: String| {
            if d < jour {
                format!(
                    "{quoi} : échéance dépassée depuis le {}.",
                    d.format("%d/%m/%Y")
                )
            } else {
                format!("{quoi} : à faire avant le {}.", d.format("%d/%m/%Y"))
            }
        };

        let controles: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, libelle, prochaine_le FROM ent_materiel_securite_controle \
              WHERE etablissement_id = $1 AND actif AND prochaine_le <= $2 ORDER BY prochaine_le LIMIT 500",
        )
        .bind(etab)
        .bind(limite)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        for (id, libelle, d) in controles {
            avis.push((
                format!("secu:controle:{id}:{d}:{}", palier(d)),
                id,
                phrase(d, format!("Vérification « {libelle} »")),
                None,
            ));
        }
        let prescriptions: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT id, responsable_user_id, echeance FROM ent_materiel_securite_prescription \
              WHERE etablissement_id = $1 AND levee_le IS NULL AND echeance <= $2 ORDER BY echeance LIMIT 500",
        )
        .bind(etab)
        .bind(limite)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        for (id, responsable, d) in prescriptions {
            avis.push((
                format!("secu:prescription:{id}:{d}:{}", palier(d)),
                id,
                phrase(d, "Prescription de sécurité à lever".to_string()),
                Some(responsable),
            ));
        }
        if let (_, _, Some(d)) = commission_etat_tx(&mut t, etab, &r).await? {
            if d <= limite {
                avis.push((
                    format!("secu:commission:{etab}:{d}:{}", palier(d)),
                    etab,
                    phrase(
                        d,
                        "Visite de la commission de sécurité attendue".to_string(),
                    ),
                    None,
                ));
            }
        }
        if let Some((annee, rentree, fin)) = annee_tx(&mut t, etab, jour).await? {
            let ex = exercices_tx(&mut t, etab).await?;
            let o = obligation(&ex, rentree, fin, jour, r.exercices_par_an);
            // Premier exercice : rappel à partir de deux semaines après la rentrée.
            if o.premier_mois != "fait" && jour >= rentree + Duration::days(14) {
                avis.push((
                    format!("secu:exercice:{etab}:{annee}:premier:{}", o.premier_mois),
                    annee,
                    phrase(
                        o.echeance_premier,
                        "Premier exercice d'évacuation de l'année".to_string(),
                    ),
                    None,
                ));
            }
            // Compte annuel : rappel dans les trois derniers mois.
            if o.faits < o.attendus && jour >= fin - Duration::days(90) {
                avis.push((
                    format!("secu:exercice:{etab}:{annee}:annuel"),
                    annee,
                    format!(
                        "Exercices d'évacuation : {} sur {} cette année, à compléter avant le {}.",
                        o.faits,
                        o.attendus,
                        fin.format("%d/%m/%Y")
                    ),
                    None,
                ));
            }
        }
        if !avis.is_empty() {
            let gestionnaires = self.securite_gestionnaires(&mut t, etab, jour).await?;
            for (cle, objet_id, corps, responsable) in &avis {
                let mut comptes = gestionnaires.clone();
                comptes.extend(*responsable);
                notifier_comptes(
                    &mut t,
                    &Avis {
                        etablissement_id: etab,
                        kind: KIND_ECHEANCE,
                        titre: "Sécurité des locaux",
                        corps,
                        eleve_id: None,
                        objet_id: *objet_id,
                        cle: cle.clone(),
                    },
                    &comptes,
                )
                .await?;
            }
        }
        t.commit().await.map_err(db)?;
        Ok(avis.len())
    }

    /// Passage de la tâche de fond `securite_locaux.echeances`, établissement par établissement.
    pub async fn securite_rappels_tache(&self) -> Result<usize, EntDbError> {
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("securite_locaux"),
        )
        .await
        .map_err(db)?
        {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            let jour = self.jour_etablissement(etab).await?;
            match self.securite_rappels_a(etab, jour).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(error = %e, "rappels de sécurité des locaux non exécutés pour un établissement")
                }
            }
        }
        Ok(total)
    }
}
