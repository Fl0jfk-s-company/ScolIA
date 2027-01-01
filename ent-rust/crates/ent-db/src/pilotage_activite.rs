//! Socle 47, lot PI9 (R-PI20, R-PI21, R-PI41) : indicateurs **collectifs** d'activité des personnels (cahier de textes, appels,
//! délai de réponse par service). Désactivés par défaut ; activés seulement après l'information des personnels, attestée (et la
//! consultation du CSE dans le privé d'au moins cinquante personnels). La liste des indicateurs activés est visible de tous les
//! personnels et chaque activation les en informe. Jamais de nom, jamais de classement, rien n'est enregistré : les valeurs sont
//! calculées à la demande et une case de moins de trois personnels est masquée.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

/// Nombre minimal de personnels distincts par case.
pub const PERSONNELS_MIN: i64 = 3;
/// Au-delà de ce nombre de personnels, le privé consulte son CSE avant d'activer.
pub const SEUIL_CSE: usize = 50;

pub const INDICATEURS_ACTIVITE: &[(&str, &str)] = &[
    ("cahier_tenue", "Cahier de textes renseigné, par discipline"),
    ("appels_realises", "Appels faits, par discipline"),
    ("delai_reponse", "Délai de première réponse aux familles, par service"),
];

pub const NOTE_INFORMATION: &str = "Ces chiffres sont collectifs : aucun nom, aucun classement, aucune case de moins de trois personnes. Chacun voit son propre tableau dans « Mon activité ».";

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Attestation {
    pub id: Uuid,
    pub indicateur_code: String,
    pub nature: String,
    pub date_acte: NaiveDate,
    pub instance_libelle: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndicateurActivite {
    pub code: String,
    pub libelle: String,
    pub actif: bool,
    pub attestations: Vec<Attestation>,
    /// Natures d'attestation encore exigées avant d'activer.
    pub manque: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LigneActivite {
    /// Discipline ou service.
    pub libelle: String,
    /// Moins de trois personnels : aucune valeur.
    pub masque: bool,
    pub valeur: Option<String>,
    pub detail: Option<String>,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn libelle_de(code: &str) -> Result<&'static str, EntDbError> {
    INDICATEURS_ACTIVITE.iter().find(|(c, _)| *c == code).map(|(_, l)| *l).ok_or_else(introuvable)
}

/// Une case : masquée sous trois personnels distincts.
fn ligne(libelle: String, personnels: i64, valeur: String, detail: Option<String>) -> LigneActivite {
    if personnels < PERSONNELS_MIN {
        return LigneActivite { libelle, masque: true, valeur: None, detail: None };
    }
    LigneActivite { libelle, masque: false, valeur: Some(valeur), detail }
}

impl PgEnt {
    async fn activite_exiger(&self, etab: Uuid, acteur: Uuid, role: &str, action: Action) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, action).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Les trois indicateurs, leur état et leurs attestations : visibles de tous les personnels (R-PI41).
    pub async fn pilotage_activite_liste(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<IndicateurActivite>, EntDbError> {
        self.activite_exiger(etab, acteur, role, Action::PilotageMonActivite).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let attestations: Vec<Attestation> = sqlx::query_as(
            "SELECT id, indicateur_code, nature, date_acte, instance_libelle FROM pil_attestation_personnel \
             WHERE etablissement_id = $1 ORDER BY date_acte, cree_le",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let actifs: Vec<String> = sqlx::query_scalar("SELECT indicateur_code FROM pil_activite_activation WHERE etablissement_id = $1 AND actif")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let exigees = self.activite_exigees(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(INDICATEURS_ACTIVITE
            .iter()
            .map(|(code, libelle)| {
                let a: Vec<Attestation> = attestations.iter().filter(|a| a.indicateur_code == *code).cloned().collect();
                IndicateurActivite {
                    code: code.to_string(),
                    libelle: libelle.to_string(),
                    actif: actifs.iter().any(|c| c == code),
                    manque: exigees.iter().filter(|n| !a.iter().any(|x| x.nature == **n)).map(|n| n.to_string()).collect(),
                    attestations: a,
                }
            })
            .collect())
    }

    /// L'information des personnels toujours ; la consultation du CSE dans le privé (ou faute de profil) d'au moins cinquante.
    async fn activite_exigees(&self, tx: &mut TenantTx<'_>, etab: Uuid) -> Result<Vec<&'static str>, EntDbError> {
        let public: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_param_eleve_profil WHERE etablissement_id = $1 AND profil = 'public')",
        )
        .bind(etab)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        let n = crate::accueil_as10::personnels(tx, etab).await?.len();
        Ok(if !public && n >= SEUIL_CSE { vec!["information", "consultation_cse"] } else { vec!["information"] })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn pilotage_activite_attester(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        nature: &str,
        date_acte: NaiveDate,
        instance: Option<&str>,
    ) -> Result<Uuid, EntDbError> {
        self.activite_exiger(etab, acteur, role, Action::PilotageParametrer).await?;
        libelle_de(code)?;
        if !matches!(nature, "information" | "consultation_cse" | "consultation_instance") {
            return Err(refus("nature d'attestation inconnue"));
        }
        let instance = instance.map(str::trim).filter(|s| !s.is_empty());
        if nature != "information" && instance.is_none() {
            return Err(refus("indiquez l'instance consultée"));
        }
        if instance.is_some_and(|s| s.chars().count() > 200) {
            return Err(refus("le nom de l'instance est trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if date_acte > self.aujourdhui_etablissement_conn(&mut tx, etab).await? {
            return Err(refus("la date de l'acte est à venir"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO pil_attestation_personnel (id, etablissement_id, indicateur_code, nature, date_acte, instance_libelle, saisi_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(code)
        .bind(nature)
        .bind(date_acte)
        .bind(instance)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Une attestation saisie par erreur se retire tant que l'indicateur n'est pas activé.
    pub async fn pilotage_activite_retirer_attestation(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        self.activite_exiger(etab, acteur, role, Action::PilotageParametrer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: Option<bool> = sqlx::query_scalar(
            "SELECT coalesce((SELECT actif FROM pil_activite_activation v WHERE v.etablissement_id = a.etablissement_id \
                              AND v.indicateur_code = a.indicateur_code), false) \
             FROM pil_attestation_personnel a WHERE a.etablissement_id = $1 AND a.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match actif {
            None => return Err(introuvable()),
            Some(true) => return Err(refus("désactivez d'abord l'indicateur")),
            Some(false) => {}
        }
        sqlx::query("DELETE FROM pil_attestation_personnel WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Active ou désactive. L'activation exige les attestations et informe tous les personnels, avec la note.
    pub async fn pilotage_activite_activer(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str, actif: bool) -> Result<(), EntDbError> {
        self.activite_exiger(etab, acteur, role, Action::PilotageParametrer).await?;
        let libelle = libelle_de(code)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if actif {
            let exigees = self.activite_exigees(&mut tx, etab).await?;
            let faites: Vec<String> =
                sqlx::query_scalar("SELECT nature FROM pil_attestation_personnel WHERE etablissement_id = $1 AND indicateur_code = $2")
                    .bind(etab)
                    .bind(code)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
            if exigees.iter().any(|n| !faites.iter().any(|f| f == n)) {
                return Err(refus("attestez d'abord l'information des personnels (et, s'il y a lieu, la consultation du CSE)"));
            }
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pil_activite_activation WHERE etablissement_id = $1 AND indicateur_code = $2 AND actif)",
        )
        .bind(etab)
        .bind(code)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO pil_activite_activation (etablissement_id, indicateur_code, actif, modifie_par_user_id) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id, indicateur_code) DO UPDATE SET actif = EXCLUDED.actif, \
                modifie_par_user_id = EXCLUDED.modifie_par_user_id, modifie_le = now()",
        )
        .bind(etab)
        .bind(code)
        .bind(actif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if actif && !deja {
            let comptes = crate::accueil_as10::personnels(&mut tx, etab).await?;
            let acte = Uuid::new_v4();
            let corps = format!("Nouvel indicateur collectif : {libelle}. {NOTE_INFORMATION}");
            let avis = crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "pilotage.activite_activee",
                titre: "Pilotage : un indicateur d'activité est activé",
                corps: &corps,
                eleve_id: None,
                objet_id: acte,
                cle: format!("pilotage:activite:{acte}"),
            };
            crate::notif_modules::notifier_comptes(&mut tx, &avis, &comptes).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Valeurs d'un indicateur activé, de la rentrée à la veille, par discipline ou service (ordre alphabétique : jamais de
    /// classement) ; aucune ligne de total, qui révélerait une case masquée.
    pub async fn pilotage_activite_valeurs(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str) -> Result<Vec<LigneActivite>, EntDbError> {
        self.activite_exiger(etab, acteur, role, Action::PilotageLire).await?;
        libelle_de(code)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pil_activite_activation WHERE etablissement_id = $1 AND indicateur_code = $2 AND actif)",
        )
        .bind(etab)
        .bind(code)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !actif {
            return Err(refus("cet indicateur n'est pas activé"));
        }
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let debut: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin \
             ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(debut) = debut else {
            return Ok(Vec::new());
        };
        let lignes = if code == "delai_reponse" {
            // Première réponse d'un **personnel** (jamais le second parent ni l'élève) après l'arrivée du fil dans la boîte ; les
            // demandes restées sans réponse sont comptées à part. Les boîtes confidentielles (C3) n'y figurent jamais.
            let l: Vec<(String, i64, i64, i64, Option<f64>)> = sqlx::query_as(
                "SELECT b.libelle, count(DISTINCT r.auteur_user_id), count(r.auteur_user_id), count(*) - count(r.auteur_user_id), \
                        percentile_cont(0.5) WITHIN GROUP (ORDER BY extract(epoch FROM r.created_at - t.cree_le) / 3600.0) \
                 FROM ent_msg_traitement t \
                 JOIN ent_msg_boite b ON b.etablissement_id = t.etablissement_id AND b.id = t.boite_id AND b.sensibilite = 'C2' \
                 JOIN ent_msg_fil f ON f.etablissement_id = t.etablissement_id AND f.id = t.fil_id \
                 LEFT JOIN LATERAL (SELECT m.auteur_user_id, m.created_at FROM ent_msg m \
                                WHERE m.etablissement_id = t.etablissement_id AND m.fil_id = t.fil_id \
                                  AND m.created_at > t.cree_le AND m.auteur_user_id <> f.created_by_user_id \
                                  AND EXISTS (SELECT 1 FROM ent_membership mb WHERE mb.etablissement_id = m.etablissement_id \
                                              AND mb.user_id = m.auteur_user_id AND mb.role NOT IN ('eleve', 'parent')) \
                                  AND NOT EXISTS (SELECT 1 FROM ent_msg_participant p JOIN ent_personne pe ON pe.id = p.personne_id \
                                              WHERE p.etablissement_id = m.etablissement_id AND p.fil_id = m.fil_id \
                                                AND p.cote = 'famille' AND pe.user_id = m.auteur_user_id) \
                                ORDER BY m.created_at LIMIT 1) r ON true \
                 WHERE t.etablissement_id = $1 AND t.cree_le >= $2::date AND t.cree_le < $3::date \
                 GROUP BY b.libelle ORDER BY b.libelle",
            )
            .bind(etab)
            .bind(debut)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            l.into_iter()
                .map(|(lib, n, repondues, sans, heures)| {
                    let heures = heures.unwrap_or_default();
                    let v = if heures < 48.0 { format!("{} h", heures.round()) } else { format!("{} j", (heures / 24.0).round()) };
                    ligne(lib, n, v, Some(format!("médiane sur {repondues} demandes répondues, {sans} sans réponse")))
                })
                .collect()
        } else {
            let fait = if code == "cahier_tenue" {
                "EXISTS (SELECT 1 FROM ent_cdt_entree c WHERE c.etablissement_id = s.etablissement_id AND c.seance_id = s.id \
                         AND c.etat IN ('publiee','programmee'))"
            } else {
                "EXISTS (SELECT 1 FROM ent_appel a WHERE a.etablissement_id = s.etablissement_id AND a.creneau_id = s.creneau_id \
                         AND a.jour = s.jour AND a.statut = 'clos')"
            };
            let sql = format!(
                "SELECT s.matiere_libelle, count(DISTINCT s.prof_user_id), count(*) FILTER (WHERE {fait}), count(*) \
                 FROM ent_edt_seance s \
                 WHERE s.etablissement_id = $1 AND s.jour >= $2 AND s.jour < $3 AND s.etat IN ('prevue','modifiee','ajoutee') \
                 GROUP BY s.matiere_libelle ORDER BY s.matiere_libelle"
            );
            let l: Vec<(String, i64, i64, i64)> = sqlx::query_as(&sql).bind(etab).bind(debut).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
            l.into_iter()
                .map(|(lib, n, faits, dues)| {
                    let taux = (faits as f64 * 1000.0 / dues.max(1) as f64).round() / 10.0;
                    let taux = format!("{taux} %").replace('.', ",");
                    ligne(lib, n, taux, Some(format!("{faits} séances sur {dues}")))
                })
                .collect()
        };
        tx.commit().await.map_err(db)?;
        Ok(lignes)
    }
}
