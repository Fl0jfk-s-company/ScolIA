//! Socle 47 (pilotage), lot PI1 : catalogue des indicateurs (référence globale), paramètres de l'établissement et périodes de calcul.
//! Les règles du secret statistique sont dans `domain_eleve::pilotage` (pures) ; la porte unique de lecture des valeurs viendra avec le
//! calcul (PI3). Rien ici ne lit ni ne nomme un élève. Droits : `pilotage.lire`, `pilotage.parametrer` (aucun rôle par défaut).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, Duration, NaiveDate};
use domain_eleve::pilotage::{self, Axe, ErreurPilotage, Sensibilite};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

/// Un indicateur tel que l'établissement le voit : seuil appliqué, axes autorisés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndicateurCatalogue {
    pub code: String,
    pub domaine: String,
    pub libelle: String,
    pub sensibilite: String,
    pub unite: String,
    pub periode_min: String,
    pub k: i64,
    pub complement: bool,
    pub axes: Vec<String>,
}

/// Une version de la définition d'un indicateur (fiche « ⓘ »).
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct VersionFiche {
    pub version: i32,
    pub valide_du: chrono::NaiveDate,
    pub definition: String,
    pub formule: Option<String>,
    pub denominateur: Option<String>,
    pub periode_min: String,
}

/// Fiche d'un indicateur : ce qu'il compte, d'où, et ses versions (la première est celle en vigueur).
#[derive(Debug, Clone, serde::Serialize)]
pub struct FicheIndicateur {
    pub code: String,
    pub libelle: String,
    pub source: String,
    pub seuil_k: i64,
    pub axes: Vec<String>,
    pub versions: Vec<VersionFiche>,
}

/// Un indicateur tel que celui qui règle le pilotage le voit : masqués compris, avec le seuil de départ et le seuil appliqué.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndicateurReglage {
    pub code: String,
    pub domaine: String,
    pub libelle: String,
    pub k_defaut: i64,
    pub k: i64,
    pub masque: bool,
}

/// Au-delà, plus aucune cellule d'un établissement ne s'afficherait (et la colonne est un SMALLINT).
const SEUIL_MAX: i64 = 1000;

/// Droits qu'un indicateur exige de son lecteur, d'après sa colonne `lecteurs_action` (« a + b » : tous exigés). `assiduite.statistiques`,
/// prévu par la conception, n'existe pas au catalogue des actions : il se traduit par le droit de lire les absences de l'établissement.
/// `None` (droit inconnu) : personne ne lit l'indicateur, plutôt que tout le monde.
pub(crate) fn actions_requises(lecteurs: &str) -> Option<Vec<Action>> {
    lecteurs
        .split('+')
        .map(|a| match a.trim() {
            "assiduite.statistiques" => Some(Action::AbsencesLire),
            autre => Action::parse(autre),
        })
        .collect()
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur(e: ErreurPilotage) -> EntDbError {
    match e {
        ErreurPilotage::SeuilBaisse => {
            refus("le seuil ne peut pas être inférieur à celui de l'indicateur")
        }
        ErreurPilotage::SeuilInvalide => refus("le seuil minimal est de 5"),
        ErreurPilotage::AxeInterdit => refus("cet axe n'est jamais permis"),
        ErreurPilotage::TropDAxes => refus("au plus deux axes se croisent"),
        ErreurPilotage::CroisementInterdit => {
            refus("ce croisement est interdit pour cet indicateur")
        }
        ErreurPilotage::PeriodeTropFine => {
            refus("période plus fine que celle permise pour cet indicateur")
        }
        ErreurPilotage::ReserveAuService => refus("indicateur réservé au service concerné"),
    }
}

#[derive(sqlx::FromRow)]
struct LigneIndicateur {
    code: String,
    domaine_code: String,
    libelle: String,
    sensibilite: String,
    unite: String,
    version_id: Uuid,
    periode_min: String,
    k_defaut: i16,
    complement: bool,
    masque: Option<bool>,
    k_etab: Option<i16>,
    lecteurs_action: String,
}

const SELECT_INDICATEUR: &str = "SELECT i.code, i.domaine_code, i.libelle, i.sensibilite, i.unite, v.id AS version_id, v.periode_min, \
        v.k_defaut, v.complement, p.masque, p.k AS k_etab, i.lecteurs_action \
     FROM ref_pil_indicateur i \
     JOIN ref_pil_indicateur_version v ON v.indicateur_code = i.code \
          AND v.version = (SELECT max(version) FROM ref_pil_indicateur_version WHERE indicateur_code = i.code AND valide_du <= $2) \
     LEFT JOIN pil_parametre_indicateur p ON p.etablissement_id = $1 AND p.indicateur_code = i.code \
     WHERE (i.actif_par_defaut OR p.indicateur_code IS NOT NULL)";

impl PgEnt {
    async fn pilotage_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// L'acteur a-t-il, sur tout l'établissement, chacun des droits exigés par l'indicateur (en plus de `pilotage.lire`) ?
    pub(crate) async fn pilotage_peut_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lecteurs: &str,
    ) -> Result<bool, EntDbError> {
        let Some(actions) = actions_requises(lecteurs) else {
            return Ok(false);
        };
        for action in actions {
            if !self
                .a_action_etablissement(etab, acteur, role, action)
                .await?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn pilotage_axes(
        conn: &mut sqlx::PgConnection,
        version: Uuid,
    ) -> Result<Vec<String>, EntDbError> {
        let v: Vec<(String,)> = sqlx::query_as("SELECT axe_code FROM ref_pil_indicateur_axe WHERE indicateur_version_id = $1 ORDER BY ordre")
            .bind(version)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        Ok(v.into_iter().map(|(a,)| a).collect())
    }

    /// IND-100 : la fiche d'un indicateur visible (un indicateur masqué ou réservé est introuvable).
    pub async fn pilotage_fiche(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
    ) -> Result<FicheIndicateur, EntDbError> {
        let i = self
            .pilotage_catalogue(etab, acteur, role)
            .await?
            .into_iter()
            .find(|i| i.code == code)
            .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (source,): (String,) = sqlx::query_as("SELECT d.libelle FROM ref_pil_indicateur i JOIN ref_pil_domaine d ON d.code = i.domaine_code WHERE i.code = $1")
            .bind(code)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let versions: Vec<VersionFiche> = sqlx::query_as(
            "SELECT version, valide_du, definition, formule, denominateur, periode_min FROM ref_pil_indicateur_version \
              WHERE indicateur_code = $1 ORDER BY version DESC",
        )
        .bind(code)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(FicheIndicateur {
            code: i.code,
            libelle: i.libelle,
            source,
            seuil_k: i.k,
            axes: i.axes,
            versions,
        })
    }

    /// Catalogue visible de l'établissement : sans les indicateurs réservés au service (S2) ni ceux qu'il a masqués ; chaque ligne porte
    /// le seuil **réellement appliqué** (celui de l'indicateur, relevé le cas échéant par l'établissement).
    pub async fn pilotage_catalogue(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<IndicateurCatalogue>, EntDbError> {
        self.pilotage_exiger(etab, acteur, role, Action::PilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let lignes: Vec<LigneIndicateur> =
            sqlx::query_as(&format!("{SELECT_INDICATEUR} ORDER BY i.code"))
                .bind(etab)
                .bind(jour)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        // Une poignée de combinaisons de droits au catalogue : chacune n'est vérifiée qu'une fois, la transaction rendue (jamais deux
        // connexions à la fois).
        drop(tx);
        let mut droits: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
        for l in &lignes {
            if let std::collections::hash_map::Entry::Vacant(e) =
                droits.entry(l.lecteurs_action.clone())
            {
                e.insert(
                    self.pilotage_peut_lire(etab, acteur, role, &l.lecteurs_action)
                        .await?,
                );
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut sortie = Vec::new();
        for l in lignes {
            let Some(sens) = Sensibilite::depuis(&l.sensibilite) else {
                continue;
            };
            if sens == Sensibilite::S2 || l.masque == Some(true) {
                continue;
            }
            if droits.get(&l.lecteurs_action) != Some(&true) {
                continue;
            }
            let k = pilotage::k_applique(i64::from(l.k_defaut), sens, l.k_etab.map(i64::from))
                .map_err(erreur)?;
            sortie.push(IndicateurCatalogue {
                code: l.code,
                domaine: l.domaine_code,
                libelle: l.libelle,
                sensibilite: l.sensibilite,
                unite: l.unite,
                periode_min: l.periode_min,
                k,
                complement: l.complement,
                axes: Self::pilotage_axes(&mut tx, l.version_id).await?,
            });
        }
        Ok(sortie)
    }

    /// Réglages des indicateurs (droit `pilotage.parametrer`) : les masqués y restent, pour pouvoir les rétablir. Les indicateurs réservés au
    /// service n'y figurent pas, ils ne se paramètrent pas.
    pub async fn pilotage_parametrage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<IndicateurReglage>, EntDbError> {
        self.pilotage_exiger(etab, acteur, role, Action::PilotageParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let lignes: Vec<LigneIndicateur> =
            sqlx::query_as(&format!("{SELECT_INDICATEUR} ORDER BY i.code"))
                .bind(etab)
                .bind(jour)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let mut sortie = Vec::new();
        for l in lignes {
            let Some(sens) = Sensibilite::depuis(&l.sensibilite) else {
                continue;
            };
            if sens == Sensibilite::S2 {
                continue;
            }
            let k_defaut =
                pilotage::k_applique(i64::from(l.k_defaut), sens, None).map_err(erreur)?;
            let k = pilotage::k_applique(i64::from(l.k_defaut), sens, l.k_etab.map(i64::from))
                .map_err(erreur)?;
            sortie.push(IndicateurReglage {
                code: l.code,
                domaine: l.domaine_code,
                libelle: l.libelle,
                k_defaut,
                k,
                masque: l.masque == Some(true),
            });
        }
        Ok(sortie)
    }

    /// PIL (S-4700) : masque ou rétablit un indicateur et relève son seuil k. Baisser k sous celui de l'indicateur, ou sous 5, est refusé ;
    /// un indicateur réservé au service ne se paramètre pas.
    pub async fn pilotage_parametrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        masque: bool,
        k: Option<i64>,
    ) -> Result<(), EntDbError> {
        self.pilotage_exiger(etab, acteur, role, Action::PilotageParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let l: Option<LigneIndicateur> =
            sqlx::query_as(&format!("{SELECT_INDICATEUR} AND i.code = $3"))
                .bind(etab)
                .bind(jour)
                .bind(code)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let l = l.ok_or_else(introuvable)?;
        let sens = Sensibilite::depuis(&l.sensibilite).ok_or_else(introuvable)?;
        pilotage::k_applique(i64::from(l.k_defaut), sens, k).map_err(erreur)?;
        if k.is_some_and(|k| k > SEUIL_MAX) {
            return Err(refus("le seuil ne dépasse pas 1000"));
        }
        sqlx::query(
            "INSERT INTO pil_parametre_indicateur (id, etablissement_id, indicateur_code, masque, k, modifie_par_user_id) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id, indicateur_code) DO UPDATE SET masque = EXCLUDED.masque, k = EXCLUDED.k, \
                modifie_par_user_id = EXCLUDED.modifie_par_user_id, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(code)
        .bind(masque)
        .bind(k.map(|k| k as i16))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ouvre (ou retrouve) une période de calcul dans l'année : le jour (début = fin), la semaine (du lundi au dimanche), le mois civil, le
    /// trimestre, la période d'évaluation ou l'année ; jamais un intervalle libre (§8.1 règle 6).
    pub async fn pilotage_periode_assurer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        nature: &str,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.pilotage_exiger(etab, acteur, role, Action::PilotageParametrer)
            .await?;
        let regulier = match nature {
            "jour" => debut == fin,
            "semaine" => {
                debut.weekday().num_days_from_monday() == 0 && fin == debut + Duration::days(6)
            }
            "mois" => debut.day() == 1 && fin == last_of_month(debut),
            "trimestre" | "periode_evaluation" => debut <= fin && (fin - debut).num_days() <= 125,
            "annee" => debut <= fin,
            _ => return Err(refus("nature de période inconnue")),
        };
        if !regulier {
            return Err(refus(
                "la période doit être un jour, une semaine, un mois ou une période du calendrier",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let borne: Option<(NaiveDate, NaiveDate)> =
            sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(annee)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (a_debut, a_fin) = borne.ok_or_else(introuvable)?;
        if debut < a_debut || fin > a_fin {
            return Err(conflit("la période sort de l'année scolaire"));
        }
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO pil_periode (id, etablissement_id, annee_id, nature, debut, fin) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id, nature, debut, fin) DO UPDATE SET annee_id = pil_periode.annee_id RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(nature)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Contrôle un croisement d'axes demandé pour un indicateur : axes déclarés par la version, au plus deux, aucun interdit, aucun
    /// croisement interdit (règles 5 et 7), période permise (règle 6). Ne calcule rien.
    pub async fn pilotage_demande_controler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        axes: &[&str],
        periode: &str,
        etablissement_entier: bool,
    ) -> Result<(), EntDbError> {
        self.pilotage_exiger(etab, acteur, role, Action::PilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let l: Option<LigneIndicateur> =
            sqlx::query_as(&format!("{SELECT_INDICATEUR} AND i.code = $3"))
                .bind(etab)
                .bind(jour)
                .bind(code)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let l = l.ok_or_else(introuvable)?;
        if l.masque == Some(true) {
            return Err(introuvable());
        }
        let sens = Sensibilite::depuis(&l.sensibilite).ok_or_else(introuvable)?;
        let permis = Self::pilotage_axes(&mut tx, l.version_id).await?;
        if axes.iter().any(|a| !permis.iter().any(|p| p == a)) {
            return Err(refus("axe non déclaré pour cet indicateur"));
        }
        let drapeaux: Vec<(String, bool)> =
            sqlx::query_as("SELECT code, interdit_s1 FROM ref_pil_axe WHERE code = ANY($1)")
                .bind(axes.iter().map(|a| a.to_string()).collect::<Vec<_>>())
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let liste: Vec<Axe<'_>> = axes
            .iter()
            .map(|a| Axe {
                code: a,
                interdit_s1: drapeaux.iter().any(|(c, i)| c == a && *i),
            })
            .collect();
        let interdits: Vec<(String, String)> = sqlx::query_as(
            "SELECT axe_a, axe_b FROM ref_pil_croisement_interdit WHERE indicateur_version_id = $1",
        )
        .bind(l.version_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let refs: Vec<(&str, &str)> = interdits
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        pilotage::croisement_permis(sens, &liste, &refs).map_err(erreur)?;
        let demandee =
            pilotage::Finesse::depuis(periode).ok_or_else(|| refus("période inconnue"))?;
        let minimale = pilotage::Finesse::depuis(&l.periode_min).ok_or_else(introuvable)?;
        pilotage::periode_permise(demandee, minimale, etablissement_entier).map_err(erreur)
    }
}

fn last_of_month(d: NaiveDate) -> NaiveDate {
    let (y, m) = if d.month() == 12 {
        (d.year() + 1, 1)
    } else {
        (d.year(), d.month() + 1)
    };
    NaiveDate::from_ymd_opt(y, m, 1).expect("mois valide") - Duration::days(1)
}

#[cfg(test)]
mod tests_droits {
    use super::*;

    #[test]
    fn les_droits_d_un_indicateur_s_ajoutent_et_un_droit_inconnu_ferme() {
        assert_eq!(
            actions_requises("pilotage.lire"),
            Some(vec![Action::PilotageLire])
        );
        assert_eq!(
            actions_requises("pilotage.lire + assiduite.statistiques"),
            Some(vec![Action::PilotageLire, Action::AbsencesLire])
        );
        assert_eq!(actions_requises("pilotage.lire + rien.du_tout"), None);
    }
}
