//! Socle 12, lot AS10 : **appel hors ligne**, côté serveur (`12_ASSIDUITE.md` §9.4 ; R-AS9, R-AS10, R-AS11 ; CA-06, CA-07,
//! CA-45, CA-47). Migration 2293.
//!
//! Le téléphone note chaque geste comme une **opération** (`operation_id` UUID, élève, état, heure de l'appareil, version
//! de base de la ligne) et les envoie **par lot** au retour du réseau. Le serveur :
//! 1. **relit les droits** à la réception (la personne doit pouvoir pointer cet appel : intervenant, délégué, vie scolaire) ;
//! 2. applique chaque opération **une seule fois** (`operation_id` unique : un lot reçu deux fois rend les mêmes résultats) ;
//! 3. **refuse** toute opération sur un appel d'un autre jour que la veille ou le jour même (R-AS11) ;
//! 4. ne **réécrit jamais** une ligne changée depuis la version de base : `compatible` si rien n'est à écrire (déjà dans cet
//!    état, ou un constat d'adulte gagne sur un « absent », R-AS10), sinon `conflit` visible de la vie scolaire, qui tranche ;
//! 5. sur un appel déjà validé par un autre intervenant, ne modifie rien : même état = `compatible`, sinon `conflit`.
//!
//! Un lot peut demander la **validation** de l'appel (« Appel fait ») : elle se fait après les opérations, avec le canal
//! `hors_ligne`. Les écritures passent par le pointage ordinaire (`pointer_ligne_v2`) : historique, canal et effets sont ceux
//! de l'appel web.
//!
//! **Limites** : pas de lien avec la session d'appareil (socle 11 : appareil révoqué refusé ailleurs) ; l'avis aux familles
//! d'un appel reçu après la demi-journée ne précise pas encore l'heure de la séance ; le journal reçu est effacé
//! après trois mois ; le cache chiffré et le journal local sont dans les applications.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::assiduite_as2::{AppelV2, CorrectionLigne, SaisieLigne, ValidationAppel};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use crate::vie_scolaire::db;
use ent_auth::Action;

/// Durée de conservation du journal des gestes hors ligne.
pub const CONSERVATION_OPERATIONS_MOIS: i32 = 3;

/// Opérations d'un lot au plus (un appel compte rarement plus de 40 élèves ; marge pour les corrections).
pub const MAX_OPERATIONS: usize = 200;

#[derive(Debug, Clone, Deserialize)]
pub struct OperationHorsLigne {
    pub operation_id: Uuid,
    pub eleve_id: Uuid,
    pub etat: String,
    pub minutes: Option<i32>,
    pub lieu_code: Option<String>,
    pub saisie_appareil_le: DateTime<Utc>,
    /// Version de la ligne vue par l'appareil au téléchargement ; absente : on suppose « non pointé ».
    pub version_base: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LotHorsLigne {
    pub operations: Vec<OperationHorsLigne>,
    /// Demande « Appel fait » après les opérations (`confirme_non_pointes` comme au web).
    pub valider: Option<ValiderLot>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ValiderLot {
    #[serde(default)]
    pub confirme_non_pointes: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ResultatOperation {
    pub operation_id: Uuid,
    pub resultat: String,
    pub raison_code: Option<String>,
    /// `true` : déjà reçue dans un lot précédent (rejeu), résultat rendu tel quel.
    pub rejouee: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReponseLot {
    pub resultats: Vec<ResultatOperation>,
    pub valide: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct OperationRevoquee {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub personne: String,
    pub appareil: String,
    pub revoque_le: chrono::DateTime<chrono::Utc>,
    pub motif: String,
    pub etat: String,
    pub resultat: String,
    pub recue_le: chrono::DateTime<chrono::Utc>,
}

/// Nombre de refus d'accès dans une journée à partir duquel on alerte.
pub const SEUIL_REFUS: i64 = 5;

#[derive(Debug, Clone, serde::Serialize)]
pub struct RefusRepetes {
    pub jour: chrono::NaiveDate,
    pub personne: String,
    pub refus: i64,
    pub appels: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConflitVue {
    pub operation_id: Uuid,
    pub appel_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub jour: Option<NaiveDate>,
    pub etat_propose: String,
    pub minutes: Option<i32>,
    pub lieu_code: Option<String>,
    pub raison_code: String,
    pub raison_libelle: String,
    pub saisie_appareil_le: DateTime<Utc>,
    pub recue_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrancherConflit {
    /// `appliquer` (l'opération hors ligne s'écrit) ou `ecarter` (la ligne du serveur reste).
    pub decision: String,
    /// Motif court, obligatoire pour appliquer (correction d'un appel).
    pub motif: Option<String>,
}

pub fn libelle_raison(code: &str) -> &'static str {
    match code {
        "deja_a_jour" => "La ligne était déjà dans cet état",
        "constat_adulte_gagne" => "Un adulte a constaté la présence ou la localisation : il l'emporte sur « absent »",
        "ligne_modifiee" => "La ligne a changé depuis le téléchargement de l'appel",
        "appel_deja_valide" => "L'appel avait déjà été validé par un autre intervenant",
        "trop_ancienne" => "Opération sur un appel de plus d'un jour",
        "ligne_inconnue" => "L'élève n'est pas dans cet appel",
        _ => "Saisie invalide",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Appliquer,
    Compatible(&'static str),
    Conflit(&'static str),
}

const ETATS_ADULTE: [&str; 5] = ["present", "retard", "localise", "attendu_ailleurs", "present_dispense"];

/// Règle pure (R-AS10) : que faire d'une opération face à la ligne actuelle du serveur ?
/// `modifiee` : la ligne a changé depuis la version de base de l'appareil.
pub fn decider(appel_ouvert: bool, ligne_etat: &str, ligne_minutes: Option<i32>, modifiee: bool, op_etat: &str, op_minutes: Option<i32>) -> Decision {
    if ligne_etat == op_etat && (op_etat != "retard" || ligne_minutes == op_minutes || op_minutes.is_none()) {
        return Decision::Compatible("deja_a_jour");
    }
    if !appel_ouvert {
        if op_etat == "absent" && ETATS_ADULTE.contains(&ligne_etat) {
            return Decision::Compatible("constat_adulte_gagne");
        }
        return Decision::Conflit("appel_deja_valide");
    }
    if !modifiee || ligne_etat == "non_pointe" {
        return Decision::Appliquer;
    }
    if op_etat == "absent" && ETATS_ADULTE.contains(&ligne_etat) {
        return Decision::Compatible("constat_adulte_gagne");
    }
    Decision::Conflit("ligne_modifiee")
}

/// Un appel n'accepte d'opération que le jour même ou la veille (R-AS11).
pub fn jour_acceptable(jour: NaiveDate, aujourdhui: NaiveDate) -> bool {
    jour == aujourdhui || jour == aujourdhui - Duration::days(1)
}

fn resultat_de(d: &Decision) -> (&'static str, Option<&'static str>) {
    match d {
        Decision::Appliquer => ("appliquee", None),
        Decision::Compatible(r) => ("compatible", Some(r)),
        Decision::Conflit(r) => ("conflit", Some(r)),
    }
}

/// Liste d'une séance du jour, gardée sur le téléphone pour faire l'appel sans réseau (gymnase, sortie).
/// Minimisation (R-AS32) : noms des élèves seuls, et seulement les séances de la personne, pour aujourd'hui.
#[derive(Debug, Clone, Serialize)]
pub struct AppelPrepare {
    pub creneau_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: String,
    pub heure_fin: String,
    pub classe: String,
    pub matiere_libelle: String,
    pub salle: Option<String>,
    pub eleves: Vec<ElevePrepare>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElevePrepare {
    pub eleve_id: Uuid,
    pub eleve_label: String,
}

impl PgEnt {
    /// Tâche de fond : le journal des gestes hors ligne est gardé trois mois (conception §9.4), conflits compris.
    pub async fn purger_operations_appel_partout(&self) -> Result<u64, EntDbError> {
        let etabs = etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("appel_operations_purge")).await?;
        let mut n = 0;
        for etab in etabs {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            n += sqlx::query("DELETE FROM ent_appel_operation WHERE etablissement_id = $1 AND recue_le < now() - make_interval(months => $2)")
                .bind(etab)
                .bind(CONSERVATION_OPERATIONS_MOIS)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
            n += sqlx::query("DELETE FROM ent_appel_refus WHERE etablissement_id = $1 AND cree_le < now() - make_interval(months => $2)")
                .bind(etab)
                .bind(CONSERVATION_OPERATIONS_MOIS)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
            tx.commit().await.map_err(db)?;
        }
        Ok(n)
    }

    /// Séances du jour de la personne (titulaire ou remplaçante) avec leur effectif, sans ouvrir aucun appel :
    /// l'appel ne s'ouvre qu'au retour du réseau, avec le lot.
    pub async fn appels_a_preparer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<AppelPrepare>, EntDbError> {
        if !self.droits_appel(etab, acteur, role).await?.faire {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut creneaux = self.list_mes_creneaux(etab, acteur, role, jour).await?;
        creneaux = self.filtrer_creneaux_semaine_ab(etab, jour, creneaux).await?;
        creneaux.sort_by_key(|c| (c.heure_debut, c.id));
        let mut out = Vec::new();
        for c in creneaux {
            let exception = self.edt.get_exception(etab, c.id, jour).await?;
            if Self::autoriser_acteur_appel(&c, exception.as_ref(), acteur, false).is_err() {
                continue;
            }
            let effectif = self.effectif_cours(&c, jour, acteur, false).await?;
            let ids: Vec<Uuid> = effectif.iter().map(|e| e.id).collect();
            let noms = self.eleve_labels(etab, &ids).await?;
            out.push(AppelPrepare {
                creneau_id: c.id,
                jour,
                heure_debut: c.heure_debut.format("%H:%M:%S").to_string(),
                heure_fin: c.heure_fin.format("%H:%M:%S").to_string(),
                classe: c.classe,
                matiere_libelle: c.matiere_libelle,
                salle: c.salle,
                eleves: ids
                    .into_iter()
                    .map(|id| ElevePrepare { eleve_id: id, eleve_label: noms.get(&id).cloned().unwrap_or_default() })
                    .collect(),
            });
        }
        Ok(out)
    }

    /// Reçoit un lot d'opérations d'appel hors ligne. Droit : pointer cet appel (relu ici).
    pub async fn appel_lot_hors_ligne_for_actor(&self, etab: Uuid, appel_id: Uuid, acteur: Uuid, role: &str, lot: LotHorsLigne) -> Result<ReponseLot, EntDbError> {
        // « Appel fait » hors ligne sans aucun geste (tous présents) : le lot ne porte que la validation.
        if (lot.operations.is_empty() && lot.valider.is_none()) || lot.operations.len() > MAX_OPERATIONS {
            return Err(EntDbError::SaisieInvalide("lot d'opérations vide ou trop grand"));
        }
        // Droits relus à la réception : refus du lot entier (R-AS9).
        let mut appel: AppelV2 = self.appel_v2_lu(etab, appel_id, acteur, role).await?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let acceptable = jour_acceptable(appel.jour, aujourdhui);
        let mut ops = lot.operations;
        ops.sort_by_key(|o| o.saisie_appareil_le);
        let mut propres: HashMap<Uuid, i32> = HashMap::new();
        let mut resultats = Vec::with_capacity(ops.len());
        for op in ops {
            if let Some(deja) = self.operation_connue(etab, op.operation_id, appel_id, op.eleve_id).await? {
                resultats.push(ResultatOperation { operation_id: op.operation_id, resultat: deja.0, raison_code: deja.1, rejouee: true });
                continue;
            }
            let ouvert = appel.etat == "en_cours";
            let (resultat, raison): (&str, Option<&str>) = if !acceptable {
                ("refusee", Some("trop_ancienne"))
            } else if !matches!(op.etat.as_str(), "present" | "absent" | "retard" | "localise" | "present_dispense") {
                ("refusee", Some("saisie_invalide"))
            } else if let Some(ligne) = appel.lignes.iter().find(|l| l.eleve_id == op.eleve_id).cloned() {
                let modifiee = match propres.get(&op.eleve_id) {
                    Some(v) if *v == ligne.version => false,
                    _ => op.version_base.map_or(ligne.etat != "non_pointe", |b| ligne.version > b),
                };
                let d = decider(ouvert, &ligne.etat, ligne.minutes_retard, modifiee, &op.etat, op.minutes);
                if d == Decision::Appliquer {
                    let saisie = SaisieLigne { etat: op.etat.clone(), minutes: op.minutes, lieu_code: op.lieu_code.clone() };
                    match self.pointer_ligne_v2(etab, appel_id, op.eleve_id, acteur, role, saisie, "hors_ligne").await {
                        Ok(l) => {
                            propres.insert(op.eleve_id, l.version);
                            if let Some(x) = appel.lignes.iter_mut().find(|x| x.eleve_id == op.eleve_id) {
                                *x = l;
                            }
                            ("appliquee", None)
                        }
                        Err(EntDbError::SaisieInvalide(_)) => ("refusee", Some("saisie_invalide")),
                        Err(e) => return Err(e),
                    }
                } else {
                    resultat_de(&d)
                }
            } else {
                ("refusee", Some("ligne_inconnue"))
            };
            self.operation_enregistrer(etab, appel_id, acteur, &op, resultat, raison).await?;
            resultats.push(ResultatOperation { operation_id: op.operation_id, resultat: resultat.into(), raison_code: raison.map(String::from), rejouee: false });
        }
        let mut valide = false;
        if let Some(v) = lot.valider {
            let apres = self.appel_v2_lu(etab, appel_id, acteur, role).await?;
            if apres.etat == "en_cours" && acceptable {
                self.valider_appel_v2(etab, appel_id, acteur, role, ValidationAppel { confirme_non_pointes: v.confirme_non_pointes, canal: Some("hors_ligne".into()) }).await?;
                valide = true;
            }
        }
        Ok(ReponseLot { resultats, valide })
    }

    async fn operation_connue(&self, etab: Uuid, operation: Uuid, appel: Uuid, eleve: Uuid) -> Result<Option<(String, Option<String>)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query("SELECT resultat, raison_code, appel_id, eleve_id FROM ent_appel_operation WHERE etablissement_id = $1 AND operation_id = $2")
            .bind(etab)
            .bind(operation)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        match r {
            None => Ok(None),
            Some(r) => {
                // Un identifiant réutilisé pour un autre appel ou un autre élève est une erreur de l'appareil, pas un rejeu.
                if r.get::<Uuid, _>("appel_id") != appel || r.get::<Uuid, _>("eleve_id") != eleve {
                    return Err(EntDbError::SaisieInvalide("identifiant d'opération déjà utilisé"));
                }
                Ok(Some((r.get("resultat"), r.get("raison_code"))))
            }
        }
    }

    async fn operation_enregistrer(&self, etab: Uuid, appel: Uuid, auteur: Uuid, op: &OperationHorsLigne, resultat: &str, raison: Option<&str>) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Les états hors liste ne passent pas la contrainte de la table : ils sont notés « present » avec le refus.
        let etat = if matches!(op.etat.as_str(), "present" | "absent" | "retard" | "localise" | "present_dispense") { op.etat.as_str() } else { "present" };
        let minutes = op.minutes.filter(|m| (1..=600).contains(m));
        let lieu = op.lieu_code.as_deref().filter(|l| (1..=40).contains(&l.chars().count()));
        sqlx::query(
            "INSERT INTO ent_appel_operation (etablissement_id, operation_id, appel_id, eleve_id, auteur_id, etat, minutes, lieu_code,
                    saisie_appareil_le, version_base, resultat, raison_code)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(op.operation_id)
        .bind(appel)
        .bind(op.eleve_id)
        .bind(auteur)
        .bind(etat)
        .bind(minutes)
        .bind(lieu)
        .bind(op.saisie_appareil_le)
        .bind(op.version_base.filter(|v| *v >= 0))
        .bind(resultat)
        .bind(raison)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// Rattache à la session d'envoi les gestes qu'un lot vient d'enregistrer (AS10, téléphone perdu ou révoqué).
    pub async fn appel_operations_rattacher_session(&self, etab: Uuid, auteur: Uuid, session: Uuid, operations: &[Uuid]) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "UPDATE ent_appel_operation SET session_id = $3
              WHERE etablissement_id = $1 AND auteur_id = $2 AND operation_id = ANY($4) AND session_id IS NULL",
        )
        .bind(etab)
        .bind(auteur)
        .bind(session)
        .bind(operations)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// Gestes d'appel envoyés, sur les trente derniers jours, par un téléphone révoqué depuis : à vérifier.
    pub async fn appel_operations_revoquees_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<OperationRevoquee>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelCorriger).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT o.eleve_id, o.etat, o.resultat, o.recue_le, a.nom AS appareil, a.revoque_le, a.revoque_motif,
                    coalesce(nullif(btrim(u.display_name), ''), u.email) AS personne,
                    (SELECT trim(e.prenom || ' ' || e.nom) FROM ent_eleve e WHERE e.etablissement_id = o.etablissement_id AND e.id = o.eleve_id) AS eleve_nom
               FROM ent_appel_operation o
               JOIN ent_mob_appareil a ON a.etablissement_id = o.etablissement_id AND a.session_id = o.session_id
               JOIN ent_user u ON u.id = o.auteur_id
              WHERE o.etablissement_id = $1 AND a.revoque_le IS NOT NULL AND a.revoque_motif IN ('perdu', 'direction', 'acces_ferme')
                AND o.recue_le > now() - interval '30 days'
              ORDER BY o.recue_le DESC, o.operation_id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut ops: Vec<OperationRevoquee> = rows
            .iter()
            .map(|r| OperationRevoquee {
                eleve_id: r.get("eleve_id"),
                eleve_nom: r.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
                personne: r.get("personne"),
                appareil: r.get("appareil"),
                revoque_le: r.get("revoque_le"),
                motif: r.get("revoque_motif"),
                etat: r.get("etat"),
                resultat: r.get("resultat"),
                recue_le: r.get("recue_le"),
            })
            .collect();
        self.retirer_eleves_caches(etab, acteur, role, &mut ops, |x| x.eleve_id).await?;
        Ok(ops)
    }

    /// AS0 : qui s'est vu refuser au moins [`SEUIL_REFUS`] accès à un appel dans une même journée, sur sept jours.
    pub async fn appel_refus_repetes_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<RefusRepetes>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelCorriger).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<(chrono::NaiveDate, String, i64, i64)> = sqlx::query_as(
            "SELECT (r.cree_le AT TIME ZONE 'UTC')::date, coalesce(nullif(btrim(u.display_name), ''), u.email),
                    count(*), count(DISTINCT r.appel_id)
               FROM ent_appel_refus r JOIN ent_user u ON u.id = r.user_id
              WHERE r.etablissement_id = $1 AND r.cree_le > now() - interval '7 days'
              GROUP BY 1, r.user_id, 2 HAVING count(*) >= $2 ORDER BY 1 DESC, 3 DESC LIMIT 100",
        )
        .bind(etab)
        .bind(SEUIL_REFUS)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(lignes
            .into_iter()
            .map(|(jour, personne, refus, appels)| RefusRepetes { jour, personne, refus, appels })
            .collect())
    }

    /// Conflits non tranchés (vie scolaire, `appel.corriger`), plus anciens d'abord.
    pub async fn appel_conflits_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<ConflitVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelCorriger).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT o.operation_id, o.appel_id, o.eleve_id, o.etat, o.minutes, o.lieu_code, o.raison_code, o.saisie_appareil_le, o.recue_le,
                    (SELECT a.jour FROM ent_appel a WHERE a.etablissement_id = o.etablissement_id AND a.id = o.appel_id) AS jour,
                    (SELECT trim(e.prenom || ' ' || e.nom) FROM ent_eleve e WHERE e.etablissement_id = o.etablissement_id AND e.id = o.eleve_id) AS eleve_nom
               FROM ent_appel_operation o
              WHERE o.etablissement_id = $1 AND o.resultat IN ('conflit', 'refusee') AND o.tranche_decision IS NULL
              ORDER BY o.recue_le, o.operation_id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut conflits: Vec<ConflitVue> = rows
            .iter()
            .map(|r| {
                let raison: String = r.get::<Option<String>, _>("raison_code").unwrap_or_default();
                ConflitVue {
                    operation_id: r.get("operation_id"),
                    appel_id: r.get("appel_id"),
                    eleve_id: r.get("eleve_id"),
                    eleve_nom: r.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
                    jour: r.get("jour"),
                    etat_propose: r.get("etat"),
                    minutes: r.get("minutes"),
                    lieu_code: r.get("lieu_code"),
                    raison_libelle: libelle_raison(&raison).to_string(),
                    raison_code: raison,
                    saisie_appareil_le: r.get("saisie_appareil_le"),
                    recue_le: r.get("recue_le"),
                }
            })
            .collect();
        self.retirer_eleves_caches(etab, acteur, role, &mut conflits, |x| x.eleve_id).await?;
        Ok(conflits)
    }

    /// Tranche un conflit (AS-134). Droit `appel.corriger`. Une seule décision par conflit ; `appliquer` écrit la ligne
    /// comme une correction de la vie scolaire (motif obligatoire, historisé).
    pub async fn appel_conflit_trancher_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, operation: Uuid, t: TrancherConflit) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelCorriger).await?;
        if t.decision != "appliquer" && t.decision != "ecarter" {
            return Err(EntDbError::SaisieInvalide("décision inconnue"));
        }
        let motif = t.motif.as_deref().map(str::trim).filter(|m| !m.is_empty()).map(String::from);
        if t.decision == "appliquer" && motif.is_none() {
            return Err(EntDbError::SaisieInvalide("motif obligatoire pour appliquer l'opération"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query(
            "SELECT appel_id, eleve_id, etat, minutes, lieu_code, resultat, raison_code, tranche_decision FROM ent_appel_operation
              WHERE etablissement_id = $1 AND operation_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(operation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        let (resultat, deja): (String, Option<String>) = (r.get("resultat"), r.get("tranche_decision"));
        let raison: Option<String> = r.get("raison_code");
        if !matches!(resultat.as_str(), "conflit" | "refusee") || deja.is_some() {
            tx.commit().await?;
            return Err(EntDbError::ConflitDossier("conflit absent ou déjà tranché"));
        }
        let (appel, eleve): (Uuid, Uuid) = (r.get("appel_id"), r.get("eleve_id"));
        // Un envoi refusé ne s'applique que s'il l'a été pour sa seule ancienneté : les autres refus s'écartent.
        if t.decision == "appliquer" && resultat == "refusee" && raison.as_deref() != Some("trop_ancienne") {
            tx.commit().await?;
            return Err(EntDbError::SaisieInvalide("cet envoi refusé ne peut pas être appliqué"));
        }
        if t.decision == "appliquer" {
            tx.commit().await?;
            self.corriger_ligne_for_actor(
                etab,
                appel,
                eleve,
                acteur,
                role,
                CorrectionLigne {
                    etat: r.get("etat"),
                    minutes: r.get("minutes"),
                    lieu_code: r.get("lieu_code"),
                    motif_code: Some("correction_vie_scolaire".into()),
                    motif_texte: motif,
                    version_base: None,
                },
                "web",
            )
            .await?;
            tx = TenantTx::begin(self.pool(), etab).await?;
        }
        let res = sqlx::query(
            "UPDATE ent_appel_operation SET tranche_decision = $3, tranche_par = $4, tranche_le = now()
              WHERE etablissement_id = $1 AND operation_id = $2 AND resultat IN ('conflit', 'refusee') AND tranche_decision IS NULL",
        )
        .bind(etab)
        .bind(operation)
        .bind(&t.decision)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        if res.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier("conflit déjà tranché"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regle_des_conflits() {
        use Decision::*;
        // Ligne inchangée : on applique. Même état : rien à écrire.
        assert_eq!(decider(true, "non_pointe", None, false, "absent", None), Appliquer);
        assert_eq!(decider(true, "present", None, false, "absent", None), Appliquer);
        assert_eq!(decider(true, "absent", None, true, "absent", None), Compatible("deja_a_jour"));
        // R-AS10 : localisé ou présent constaté par un adulte l'emporte sur « absent » hors ligne.
        assert_eq!(decider(true, "localise", None, true, "absent", None), Compatible("constat_adulte_gagne"));
        assert_eq!(decider(true, "present", None, true, "absent", None), Compatible("constat_adulte_gagne"));
        // Autre changement : conflit à trancher, jamais d'écrasement.
        assert_eq!(decider(true, "absent", None, true, "present", None), Conflit("ligne_modifiee"));
        assert_eq!(decider(true, "localise", None, true, "retard", Some(5)), Conflit("ligne_modifiee"));
        // Un retard avec des minutes différentes n'est pas « déjà à jour ».
        assert_eq!(decider(true, "retard", Some(5), false, "retard", Some(12)), Appliquer);
        // Appel déjà validé par un autre : jamais d'écriture directe.
        assert_eq!(decider(false, "present", None, false, "present", None), Compatible("deja_a_jour"));
        assert_eq!(decider(false, "present", None, false, "absent", None), Compatible("constat_adulte_gagne"));
        assert_eq!(decider(false, "absent", None, false, "present", None), Conflit("appel_deja_valide"));
    }

    #[test]
    fn la_veille_et_le_jour_meme_seulement() {
        let j = NaiveDate::from_ymd_opt(2026, 10, 12).unwrap();
        assert!(jour_acceptable(j, j));
        assert!(jour_acceptable(j - Duration::days(1), j));
        assert!(!jour_acceptable(j - Duration::days(3), j));
        assert!(!jour_acceptable(j + Duration::days(1), j));
        assert_eq!(libelle_raison("trop_ancienne"), "Opération sur un appel de plus d'un jour");
    }
}
