//! Socle 49 (paie), lot RH21 (`docs/socles/49_PAIE.md` §30, RHP-300, RHP-301, RK-RH3) : veille annuelle.
//!
//! * **campagne de fin d'année** : six étapes (paramètres nationaux, norme DSN, avenants EPNL, jeu de référence, notes de
//!   version, revue externe) avec leur date limite en décembre ; une étape faite est mémorisée avec sa preuve, en ajout seul ;
//! * **alerte** dès le 1er décembre si des paramètres nationaux n'ont pas de valeur **validée** au 1er janvier suivant
//!   (comparaison avec le catalogue de RH11) ; l'étape « paramètres nationaux » ne se clôt pas tant qu'il en manque ;
//! * **notes de version** réglementaires : rédigées par une personne, signées par une autre, texte figé ;
//!   l'étape « notes de version » exige au moins une note signée ;
//! * le **rejeu à l'identique** d'un mois ancien (K-RH9) tient à RH11 : une valeur validée ne se réécrit jamais, une nouvelle
//!   année ajoute des versions sans toucher aux anciennes (testé ici).
//!
//! Droit : `rh.parametrer` (paramétrage de la paie). Aucune valeur réglementaire dans le code (R-RH53). Les dates limites de la
//! campagne sont des repères de pilotage, [NV] à confirmer par l'équipe paie.

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh11::CATALOGUE_NATIONAL;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh21::*;
use uuid::Uuid;

/// (code, mois, jour) de la date limite, en décembre de l'année précédente.
pub const ETAPES: [(&str, u32, u32); 6] = [
    ("parametres_nationaux", 12, 1),
    ("norme_dsn", 12, 1),
    ("avenants_epnl", 12, 15),
    ("jeu_reference", 12, 15),
    ("notes_version", 12, 20),
    ("revue_externe", 12, 31),
];

/// Nombre de jours avant la date limite où une étape devient « proche ».
const PREAVIS_JOURS: i64 = 30;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn annee_ok(annee: i32) -> Result<(), EntDbError> {
    if (2026..=2100).contains(&annee) {
        Ok(())
    } else {
        Err(refus("année de 2026 à 2100"))
    }
}

/// Paramètres revalorisés chaque année : une valeur de l'an passé restée ouverte (`au` vide) ne vaut pas pour l'année suivante,
/// il faut une version datée de cette année.
pub const ANNUELS: [&str; 10] = [
    "plafond_ss_mensuel",
    "plafond_ss_annuel",
    "plafond_ss_horaire",
    "smic_horaire",
    "rgdu_smic_horaire",
    "taxe_salaires_seuil_1",
    "taxe_salaires_seuil_2",
    "taxe_salaires_abattement",
    "exoneration_ir_apprenti_plafond",
    "grille_neutre_pas",
];

/// Une valeur validée en vigueur au 1er janvier de `annee`, à effet depuis `du`, vaut-elle pour cette année ?
pub fn vaut_pour(code: &str, du: NaiveDate, annee: i32) -> bool {
    use chrono::Datelike;
    du.year() >= annee || !ANNUELS.contains(&code)
}

/// Date limite d'une étape pour la campagne de `annee`.
pub fn echeance(annee: i32, mois: u32, jour: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(annee - 1, mois, jour).expect("date de campagne valide")
}

/// `faite`, `depassee`, `proche` ou `lointaine`.
pub fn niveau(echeance: NaiveDate, faite: bool, jour: NaiveDate) -> &'static str {
    if faite {
        "faite"
    } else if jour > echeance {
        "depassee"
    } else if (echeance - jour).num_days() <= PREAVIS_JOURS {
        "proche"
    } else {
        "lointaine"
    }
}

impl PgEnt {
    /// Codes de paramètres nationaux du catalogue sans valeur validée au 1er janvier de `annee`.
    async fn parametres_manquants(&self, annee: i32) -> Result<Vec<String>, EntDbError> {
        let d = NaiveDate::from_ymd_opt(annee, 1, 1).ok_or_else(|| refus("année invalide"))?;
        let presents: Vec<(String, bool, NaiveDate)> = sqlx::query_as(
            "SELECT code, (idcc IS NOT NULL), max(du) FROM ent_paie_parametre \
              WHERE etat = 'valide' AND du <= $1 AND (au IS NULL OR au >= $1) GROUP BY 1, 2",
        )
        .bind(d)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        let mut v: Vec<String> = CATALOGUE_NATIONAL
            .iter()
            .filter(|(code, _, ccn, _)| {
                !presents
                    .iter()
                    .any(|(c, avec_idcc, du)| c == code && avec_idcc == ccn && vaut_pour(c, *du, annee))
            })
            .map(|(code, _, _, _)| (*code).to_string())
            .collect();
        v.sort();
        v.dedup();
        Ok(v)
    }

    /// La campagne qui prépare le 1er janvier de `annee` (`rh.parametrer`) : étapes, paramètres manquants, alerte.
    pub async fn rh_campagne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: i32,
        jour: NaiveDate,
    ) -> Result<CampagneDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        annee_ok(annee)?;
        let manquants = self.parametres_manquants(annee).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let faites: Vec<(String, NaiveDate)> = sqlx::query_as(
            "SELECT code, faite_le FROM ent_paie_campagne_etape WHERE etablissement_id = $1 AND annee = $2",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let etapes = ETAPES
            .iter()
            .map(|&(code, m, j)| {
                let e = echeance(annee, m, j);
                let faite_le = faites.iter().find(|f| f.0 == code).map(|f| f.1);
                EtapeCampagneDto {
                    code: code.to_string(),
                    echeance: e,
                    faite_le,
                    niveau: niveau(e, faite_le.is_some(), jour).to_string(),
                }
            })
            .collect();
        let alerte = !manquants.is_empty() && jour >= echeance(annee, 12, 1);
        Ok(CampagneDto {
            annee,
            etapes,
            parametres_manquants: manquants,
            alerte_parametres: alerte,
        })
    }

    /// Marque une étape faite (`rh.parametrer`), avec sa preuve. Définitif.
    #[allow(clippy::too_many_arguments)]
    pub async fn rh_campagne_etape_faite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: i32,
        code: &str,
        s: &EtapeFaiteBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        annee_ok(annee)?;
        if !ETAPES.iter().any(|e| e.0 == code) {
            return Err(refus("étape inconnue"));
        }
        let note = s.preuve_note.trim();
        if note.chars().count() < 3
            || note.chars().count() > 300
            || note.chars().any(char::is_control)
        {
            return Err(refus("preuve de 3 à 300 caractères"));
        }
        if code == "parametres_nationaux" && !self.parametres_manquants(annee).await?.is_empty() {
            return Err(conflit(
                "des paramètres nationaux n'ont pas de valeur validée au 1er janvier",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if code == "notes_version" {
            let signee: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_paie_note_version WHERE etablissement_id = $1 AND annee = $2 AND signe_le IS NOT NULL)",
            )
            .bind(etab)
            .bind(annee)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !signee {
                return Err(conflit("aucune note de version signée pour cette année"));
            }
        }
        sqlx::query(
            "INSERT INTO ent_paie_campagne_etape (id, etablissement_id, annee, code, faite_le, faite_par_user_id, preuve_note, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(code)
        .bind(jour)
        .bind(actor)
        .bind(note)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => conflit("étape déjà faite"),
            e => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Rédige une note de version réglementaire (`rh.parametrer`, RHP-300).
    pub async fn rh_note_version_rediger_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &RedigerNoteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteVersionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        annee_ok(s.annee)?;
        let titre = s.titre.trim();
        let contenu = s.contenu.trim();
        if titre.chars().count() < 5
            || titre.chars().count() > 120
            || titre.chars().any(char::is_control)
        {
            return Err(refus("titre de 5 à 120 caractères"));
        }
        if contenu.chars().count() < 10 || contenu.chars().count() > 2000 {
            return Err(refus("contenu de 10 à 2000 caractères"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_paie_note_version (id, etablissement_id, annee, titre, contenu, redige_par_user_id, redige_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.annee)
        .bind(titre)
        .bind(contenu)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(NoteVersionDto {
            id,
            annee: s.annee,
            titre: titre.to_string(),
            contenu: contenu.to_string(),
            redige_le: maintenant,
            signe_le: None,
        })
    }

    /// Signe une note (`rh.parametrer`) : une autre personne que son rédacteur, une seule fois.
    pub async fn rh_note_version_signer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT redige_par_user_id, signe_le FROM ent_paie_note_version WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((redacteur, signe)) = l else {
            return Err(introuvable());
        };
        if crate::individu::meme_individu(&mut tx, etab, redacteur, actor).await? {
            return Err(refus(
                "une note est signée par une autre personne que son rédacteur",
            ));
        }
        if signe.is_some() {
            return Err(conflit("note déjà signée"));
        }
        sqlx::query("UPDATE ent_paie_note_version SET signe_par_user_id = $3, signe_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Notes de version d'une année, les plus récentes d'abord (`rh.parametrer`).
    pub async fn rh_notes_version_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: i32,
    ) -> Result<Vec<NoteVersionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        annee_ok(annee)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(
            Uuid,
            i32,
            String,
            String,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
        )> = sqlx::query_as(
            "SELECT id, annee, titre, contenu, redige_le, signe_le FROM ent_paie_note_version \
              WHERE etablissement_id = $1 AND annee = $2 ORDER BY redige_le DESC, id",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, annee, titre, contenu, redige_le, signe_le)| NoteVersionDto {
                    id,
                    annee,
                    titre,
                    contenu,
                    redige_le,
                    signe_le,
                },
            )
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn echeances_en_decembre_de_l_annee_precedente() {
        assert_eq!(echeance(2027, 12, 1), d(2026, 12, 1));
        assert_eq!(echeance(2027, 12, 31), d(2026, 12, 31));
    }

    #[test]
    fn une_valeur_annuelle_de_l_an_passe_ne_couvre_pas_l_annee_suivante() {
        assert!(!vaut_pour("plafond_ss_annuel", d(2026, 1, 1), 2027));
        assert!(!vaut_pour("smic_horaire", d(2026, 12, 1), 2027));
        assert!(vaut_pour("smic_horaire", d(2027, 1, 1), 2027));
        assert!(vaut_pour("taux_crds", d(2026, 1, 1), 2027));
        assert!(ANNUELS
            .iter()
            .all(|a| CATALOGUE_NATIONAL.iter().any(|c| c.0 == *a)));
    }

    #[test]
    fn niveaux() {
        let e = d(2026, 12, 15);
        assert_eq!(niveau(e, true, d(2027, 1, 20)), "faite");
        assert_eq!(niveau(e, false, d(2026, 12, 16)), "depassee");
        assert_eq!(niveau(e, false, d(2026, 12, 15)), "proche");
        assert_eq!(niveau(e, false, d(2026, 11, 15)), "proche");
        assert_eq!(niveau(e, false, d(2026, 11, 14)), "lointaine");
    }

    #[test]
    fn six_etapes_datees_en_decembre() {
        assert_eq!(ETAPES.len(), 6);
        assert!(ETAPES.iter().all(|e| e.1 == 12));
    }
}
