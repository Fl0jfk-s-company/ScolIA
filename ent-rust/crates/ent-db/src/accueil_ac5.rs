//! Socle 14, lot AC5 « comptes rendus d'exercice, registre de sécurité et rappels ».
//!
//! * **R-AC23** un compte rendu par alerte **levée** ; les chiffres sont repris de l'alerte par le serveur à la première
//!   rédaction. Modifiable tant qu'il n'est pas validé par la direction (`accueil.securite.valider`), puis figé.
//! * **R-AC24** actions d'amélioration avec responsable et échéance ; après validation, seule la mention « faite » s'ajoute.
//! * **R-AC25** rappels d'exercice : périodicité réglée par l'établissement ; les valeurs par défaut sont une
//!   **proposition**, pas une obligation réglementaire. Affichage seulement, aucun envoi.

use crate::accueil_ac4::KINDS_ALERTE;
use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Months, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::accueil::AlerteDto;
use ent_types::accueil_securite::*;
use serde_json::json;
use uuid::Uuid;

/// Périodicité **proposée** (mois) quand l'établissement n'a rien réglé ; 0 : pas de rappel. Ce n'est pas un texte
/// réglementaire.
pub(crate) fn frequence_proposee(kind: &str) -> i32 {
    match kind {
        "incendie" => 6,
        "intrusion" | "confinement" => 12,
        _ => 0,
    }
}

/// État d'un rappel et date limite.
pub(crate) fn etat_rappel(
    frequence_mois: i32,
    dernier: Option<NaiveDate>,
    jour: NaiveDate,
) -> (&'static str, Option<NaiveDate>) {
    if frequence_mois <= 0 {
        return ("sans_rappel", None);
    }
    let Some(dernier) = dernier else {
        return ("jamais", None);
    };
    let limite = dernier
        .checked_add_months(Months::new(frequence_mois as u32))
        .unwrap_or(NaiveDate::MAX);
    let etat = if limite < jour {
        "en_retard"
    } else if (limite - jour).num_days() <= 30 {
        "bientot"
    } else {
        "a_jour"
    };
    (etat, Some(limite))
}

type LigneAlerte = (Uuid, String, bool, DateTime<Utc>, Option<DateTime<Utc>>);
type LigneCr = (
    Uuid,
    i32,
    i32,
    i32,
    i32,
    i32,
    Option<i32>,
    String,
    Option<String>,
    DateTime<Utc>,
    Option<String>,
    Option<DateTime<Utc>>,
);
type LigneAction = (Uuid, String, String, NaiveDate, Option<DateTime<Utc>>);

fn alerte_dto(l: LigneAlerte) -> AlerteDto {
    AlerteDto {
        id: l.0,
        kind: l.1,
        exercice: l.2,
        declenchee_le: l.3,
        levee_le: l.4,
    }
}

fn action_dto(l: LigneAction, jour: NaiveDate) -> ActionSecuriteDto {
    ActionSecuriteDto {
        en_retard: l.4.is_none() && l.3 < jour,
        id: l.0,
        libelle: l.1,
        responsable: l.2,
        echeance: l.3,
        faite_le: l.4,
    }
}

fn verifier_saisie(b: &CompteRenduSaisieDto) -> Result<(), EntDbError> {
    if b.observations.chars().count() > 4000 {
        return Err(refus("observations trop longues (4000 caractères au plus)"));
    }
    if b.duree_minutes.is_some_and(|d| !(0..=1440).contains(&d)) {
        return Err(refus("durée invalide"));
    }
    if b.actions.len() > 50 {
        return Err(refus("50 actions au plus"));
    }
    for a in &b.actions {
        let (l, r) = (
            a.libelle.trim().chars().count(),
            a.responsable.trim().chars().count(),
        );
        if !(1..=500).contains(&l) || !(1..=200).contains(&r) {
            return Err(refus("chaque action a un libellé et un responsable"));
        }
    }
    Ok(())
}

impl PgEnt {
    async fn alerte_ac5(&self, etab: Uuid, alerte_id: Uuid) -> Result<AlerteDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<LigneAlerte> = sqlx::query_as(
            "SELECT id, kind, exercice, declenchee_le, levee_le FROM ent_accueil_alerte \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(alerte_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let Some(l) = l else {
            return Err(DomainError::NotFound.into());
        };
        if l.4.is_none() {
            return Err(conflit(
                "l'alerte est encore ouverte : levez-la avant le compte rendu",
            ));
        }
        Ok(alerte_dto(l))
    }

    /// Chiffres de l'alerte : (élèves en classe, internes, visiteurs, en sécurité, manquants).
    async fn chiffres_alerte_ac5(
        &self,
        etab: Uuid,
        a: &AlerteDto,
    ) -> Result<(i32, i32, i32, i32, i32), EntDbError> {
        let zones = self.presents_par_zone_ppms_a(etab, a.declenchee_le).await?;
        let internes: usize = zones
            .iter()
            .map(|z| z.presents.len() + z.a_chercher.len() + z.infirmerie.len())
            .sum();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (en_classe,): (i64,) = sqlx::query_as(
            "SELECT count(DISTINCT li.eleve_id) FROM ent_appel_ligne li \
               JOIN ent_appel a ON a.etablissement_id = li.etablissement_id AND a.id = li.appel_id \
              WHERE li.etablissement_id = $1 AND a.jour = ent_aujourdhui_etab($1, $2) \
                AND li.etat IN ('present', 'retard')",
        )
        .bind(etab)
        .bind(a.declenchee_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (visiteurs,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(sum(1 + nb_accompagnants), 0)::bigint FROM ent_accueil_visite \
              WHERE etablissement_id = $1 AND arrivee_le <= $2 AND arrivee_le > $2 - interval '18 hours' \
                AND (depart_le IS NULL OR depart_le > $2)",
        )
        .bind(etab)
        .bind(a.declenchee_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (securite, manquants): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE statut = 'en_securite'), count(*) FILTER (WHERE statut = 'manquant') FROM \
               (SELECT DISTINCT ON (eleve_id) statut FROM ent_accueil_alerte_pointage \
                 WHERE etablissement_id = $1 AND alerte_id = $2 ORDER BY eleve_id, a DESC, cree_le DESC) d",
        )
        .bind(etab)
        .bind(a.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok((
            en_classe as i32,
            internes as i32,
            visiteurs as i32,
            securite as i32,
            manquants as i32,
        ))
    }

    /// Compte rendu d'une alerte levée, ou brouillon pré-rempli (droit `accueil.alerte`).
    pub async fn compte_rendu_alerte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        alerte_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteRenduDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let alerte = self.alerte_ac5(etab, alerte_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cr: Option<LigneCr> = sqlx::query_as(
            "SELECT c.id, c.eleves_en_classe, c.internes, c.visiteurs, c.en_securite, c.manquants, c.duree_minutes, \
                    c.observations, r.display_name, c.redige_le, v.display_name, c.valide_le \
               FROM ent_accueil_compte_rendu c \
               LEFT JOIN ent_user r ON r.id = c.redige_par \
               LEFT JOIN ent_user v ON v.id = c.valide_par \
              WHERE c.etablissement_id = $1 AND c.alerte_id = $2",
        )
        .bind(etab)
        .bind(alerte_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let actions: Vec<LigneAction> = match &cr {
            Some(c) => sqlx::query_as(
                "SELECT id, libelle, responsable, echeance, faite_le FROM ent_accueil_compte_rendu_action \
                  WHERE etablissement_id = $1 AND compte_rendu_id = $2 ORDER BY ordre",
            )
            .bind(etab)
            .bind(c.0)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?,
            None => Vec::new(),
        };
        tx.commit().await.map_err(db)?;
        if let Some(c) = cr {
            return Ok(CompteRenduDto {
                id: Some(c.0),
                alerte,
                eleves_en_classe: c.1,
                internes: c.2,
                visiteurs: c.3,
                en_securite: c.4,
                manquants: c.5,
                duree_minutes: c.6,
                observations: c.7,
                actions: actions.into_iter().map(|a| action_dto(a, jour)).collect(),
                redige_par_nom: c.8,
                redige_le: Some(c.9),
                valide_par_nom: c.10,
                valide_le: c.11,
            });
        }
        let (en_classe, internes, visiteurs, securite, manquants) =
            self.chiffres_alerte_ac5(etab, &alerte).await?;
        let duree = alerte
            .levee_le
            .map(|l| (l - alerte.declenchee_le).num_minutes().clamp(0, 1440) as i32);
        Ok(CompteRenduDto {
            id: None,
            alerte,
            eleves_en_classe: en_classe,
            internes,
            visiteurs,
            en_securite: securite,
            manquants,
            duree_minutes: duree,
            observations: String::new(),
            actions: Vec::new(),
            redige_par_nom: None,
            redige_le: None,
            valide_par_nom: None,
            valide_le: None,
        })
    }

    /// Enregistre le brouillon (droit `accueil.alerte`) ; refusé une fois validé.
    pub async fn enregistrer_compte_rendu_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        alerte_id: Uuid,
        b: &CompteRenduSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteRenduDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        verifier_saisie(b)?;
        let alerte = self.alerte_ac5(etab, alerte_id).await?;
        let chiffres = self.chiffres_alerte_ac5(etab, &alerte).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrou sur l'alerte : deux rédactions simultanées passent l'une après l'autre.
        sqlx::query(
            "SELECT id FROM ent_accueil_alerte WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(alerte_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let existant: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, valide_le FROM ent_accueil_compte_rendu \
              WHERE etablissement_id = $1 AND alerte_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(alerte_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existant {
            Some((_, Some(_))) => {
                return Err(conflit("compte rendu déjà validé : il ne se modifie plus"))
            }
            Some((id, None)) => {
                sqlx::query(
                    "UPDATE ent_accueil_compte_rendu SET observations = $3, duree_minutes = $4, redige_par = $5, \
                       redige_le = $6 WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(b.observations.trim())
                .bind(b.duree_minutes)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_accueil_compte_rendu (id, etablissement_id, alerte_id, eleves_en_classe, internes, \
                       visiteurs, en_securite, manquants, duree_minutes, observations, redige_par, redige_le) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
                )
                .bind(id)
                .bind(etab)
                .bind(alerte_id)
                .bind(chiffres.0)
                .bind(chiffres.1)
                .bind(chiffres.2)
                .bind(chiffres.3)
                .bind(chiffres.4)
                .bind(b.duree_minutes)
                .bind(b.observations.trim())
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        sqlx::query(
            "DELETE FROM ent_accueil_compte_rendu_action WHERE etablissement_id = $1 AND compte_rendu_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (ordre, a) in b.actions.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_accueil_compte_rendu_action (id, etablissement_id, compte_rendu_id, ordre, libelle, \
                   responsable, echeance) VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(ordre as i32)
            .bind(a.libelle.trim())
            .bind(a.responsable.trim())
            .bind(a.echeance)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.compte_rendu_alerte_a(etab, actor, role, alerte_id, maintenant)
            .await
    }

    /// Validation par la direction (droit `accueil.securite.valider`) : le compte rendu est alors figé.
    pub async fn valider_compte_rendu_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        alerte_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteRenduDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existant: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, valide_le FROM ent_accueil_compte_rendu \
              WHERE etablissement_id = $1 AND alerte_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(alerte_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existant {
            None => {
                return Err(conflit(
                    "aucun compte rendu à valider : enregistrez-le d'abord",
                ))
            }
            Some((_, Some(_))) => return Err(conflit("compte rendu déjà validé")),
            Some((id, None)) => id,
        };
        sqlx::query(
            "UPDATE ent_accueil_compte_rendu SET valide_par = $3, valide_le = $4 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::ACCUEIL_COMPTE_RENDU_VALIDE,
            AggregateKind::Accueil,
            id,
            None,
            json!({ "alerte_id": alerte_id }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.compte_rendu_alerte_a(etab, actor, role, alerte_id, maintenant)
            .await
    }

    /// Marque faite une action d'un compte rendu validé (droit `accueil.alerte`).
    pub async fn marquer_action_securite_faite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        action_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT x.faite_le, c.valide_le FROM ent_accueil_compte_rendu_action x \
               JOIN ent_accueil_compte_rendu c ON c.etablissement_id = x.etablissement_id AND c.id = x.compte_rendu_id \
              WHERE x.etablissement_id = $1 AND x.id = $2 FOR UPDATE OF x",
        )
        .bind(etab)
        .bind(action_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match l {
            None => return Err(DomainError::NotFound.into()),
            Some((Some(_), _)) => return Err(conflit("action déjà faite")),
            Some((None, None)) => return Err(conflit("le compte rendu n'est pas encore validé")),
            Some((None, Some(_))) => {}
        }
        sqlx::query(
            "UPDATE ent_accueil_compte_rendu_action SET faite_par = $3, faite_le = $4 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(action_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Règle la périodicité des rappels d'une nature (droit `accueil.securite.valider`).
    pub async fn regler_frequence_exercice_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &FrequenceSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        if !KINDS_ALERTE.contains(&b.kind.as_str()) {
            return Err(refus("nature d'alerte inconnue"));
        }
        if !(0..=60).contains(&b.frequence_mois) {
            return Err(refus("périodicité entre 0 (aucun rappel) et 60 mois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_accueil_exercice_reglage (etablissement_id, kind, frequence_mois, maj_par, maj_le) \
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (etablissement_id, kind) \
             DO UPDATE SET frequence_mois = EXCLUDED.frequence_mois, maj_par = EXCLUDED.maj_par, maj_le = EXCLUDED.maj_le",
        )
        .bind(etab)
        .bind(&b.kind)
        .bind(b.frequence_mois)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Registre de sécurité : alertes et exercices, actions à faire, rappels (droit `accueil.alerte`).
    pub async fn registre_securite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<RegistreSecuriteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let peut_valider = self
            .a_action_etablissement(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        type LigneEntree = (
            Uuid,
            String,
            bool,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            bool,
            Option<DateTime<Utc>>,
        );
        let entrees: Vec<LigneEntree> = sqlx::query_as(
            "SELECT a.id, a.kind, a.exercice, a.declenchee_le, a.levee_le, c.id IS NOT NULL, c.valide_le \
               FROM ent_accueil_alerte a \
               LEFT JOIN ent_accueil_compte_rendu c ON c.etablissement_id = a.etablissement_id AND c.alerte_id = a.id \
              WHERE a.etablissement_id = $1 ORDER BY a.declenchee_le DESC LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let actions: Vec<LigneAction> = sqlx::query_as(
            "SELECT x.id, x.libelle, x.responsable, x.echeance, x.faite_le FROM ent_accueil_compte_rendu_action x \
               JOIN ent_accueil_compte_rendu c ON c.etablissement_id = x.etablissement_id AND c.id = x.compte_rendu_id \
              WHERE x.etablissement_id = $1 AND c.valide_le IS NOT NULL AND x.faite_le IS NULL \
              ORDER BY x.echeance, x.ordre",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let reglages: Vec<(String, i32)> = sqlx::query_as(
            "SELECT kind, frequence_mois FROM ent_accueil_exercice_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let derniers: Vec<(String, NaiveDate)> = sqlx::query_as(
            "SELECT kind, max(ent_aujourdhui_etab($1, declenchee_le)) FROM ent_accueil_alerte \
              WHERE etablissement_id = $1 AND exercice AND levee_le IS NOT NULL GROUP BY kind",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let rappels = KINDS_ALERTE
            .iter()
            .map(|&kind| {
                let regle = reglages.iter().find(|(k, _)| k == kind).map(|(_, f)| *f);
                let frequence = regle.unwrap_or_else(|| frequence_proposee(kind));
                let dernier = derniers.iter().find(|(k, _)| k == kind).map(|(_, d)| *d);
                let (etat, limite) = etat_rappel(frequence, dernier, jour);
                RappelExerciceDto {
                    kind: kind.to_string(),
                    frequence_mois: frequence,
                    par_defaut: regle.is_none(),
                    dernier_exercice: dernier,
                    a_faire_avant: limite,
                    etat: etat.to_string(),
                }
            })
            .collect();
        Ok(RegistreSecuriteDto {
            entrees: entrees
                .into_iter()
                .map(|e| EntreeRegistreDto {
                    alerte: alerte_dto((e.0, e.1, e.2, e.3, e.4)),
                    compte_rendu_redige: e.5,
                    valide_le: e.6,
                })
                .collect(),
            actions_ouvertes: actions.into_iter().map(|a| action_dto(a, jour)).collect(),
            rappels,
            peut_valider,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etats_des_rappels() {
        let j = |m, d| NaiveDate::from_ymd_opt(2027, m, d).unwrap();
        assert_eq!(etat_rappel(0, None, j(3, 1)).0, "sans_rappel");
        assert_eq!(etat_rappel(6, None, j(3, 1)).0, "jamais");
        assert_eq!(etat_rappel(6, Some(j(1, 10)), j(3, 1)).0, "a_jour");
        assert_eq!(etat_rappel(2, Some(j(1, 10)), j(3, 1)).0, "bientot");
        assert_eq!(etat_rappel(1, Some(j(1, 10)), j(3, 1)).0, "en_retard");
    }
}
