//! Pilotage et conformité de l'internat (socle 41, lot I12) : registre des élèves internes (INT-235, C. éduc.
//! R. 442-1) et indicateurs agrégés (INT-230 à INT-232). Migration 7250.
//!
//! * Le **registre** est généré depuis les séjours d'hébergement (aucune saisie), puis **figé** (ajout seul) : une
//!   nouvelle production crée un nouveau registre. Production et lecture : direction (rôle `direction` ou `admin`) qui
//!   a `internat.gerer`. Chaque lecture est journalisée (R-IT38). Un élève protégé y figure, sans adresse.
//! * Les **indicateurs** sont des comptes, sans nom ni identifiant d'élève (`internat.lire`).
//!
//! Aucun test ne dépend de l'heure réelle : chaque commande reçoit son instant.

use crate::internat_nuit::{db, journaliser_lecture_tx, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_types::internat_pilotage::*;
use uuid::Uuid;

/// Période maximale d'un calcul d'indicateurs.
const PERIODE_MAX_JOURS: i64 = 400;

impl PgEnt {
    async fn exiger_registre(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer)
            .await?;
        if !matches!(Role::parse(role), Some(Role::Direction) | Some(Role::Admin)) {
            return Err(refus("le registre des internes est réservé à la direction"));
        }
        Ok(())
    }

    /// Produit et fige le registre des internes à une date : séjours en cours ce jour-là ou terminés dans l'année
    /// écoulée (entrées et sorties).
    pub async fn produire_registre_internes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au_date: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<RegistreDetailDto, EntDbError> {
        self.exiger_registre(etab, actor, role).await?;
        if au_date > domain_eleve::horloge::date_paris(maintenant) {
            return Err(refus("le registre se produit à une date passée ou du jour"));
        }
        let depuis = au_date - Duration::days(365);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sejours: Vec<(Uuid, String, String, Option<NaiveDate>, Option<String>, NaiveDate, Option<NaiveDate>)> =
            sqlx::query_as(
                "SELECT e.id, e.nom, e.prenom, e.date_naissance, e.sexe, s.du, s.au \
                   FROM ent_internat_sejour s JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id \
                  WHERE s.etablissement_id = $1 AND s.du <= $2 AND (s.au IS NULL OR s.au >= $3) \
                  ORDER BY e.nom, e.prenom, e.id, s.du LIMIT 2000",
            )
            .bind(etab)
            .bind(au_date)
            .bind(depuis)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;

        let ids: Vec<Uuid> = sejours.iter().map(|s| s.0).collect();
        let proteges = self.eleves_proteges_parmi(etab, &ids).await?;

        let mut lignes = Vec::with_capacity(sejours.len());
        for (eleve_id, nom, prenom, date_naissance, sexe, entree, sortie) in sejours {
            let (adresse, responsables) = if proteges.contains(&eleve_id) {
                (
                    "Adresse protégée".to_string(),
                    "Voir la direction".to_string(),
                )
            } else {
                // Les règles du dossier (socle 4) s'appliquent : une lecture refusée laisse la ligne incomplète, dite comme telle.
                match self
                    .responsables_eleve_for_actor(etab, actor, role, eleve_id)
                    .await
                {
                    Ok(r) => {
                        let actifs: Vec<_> = r
                            .into_iter()
                            .filter(|r| r.autorite_parentale && r.actif)
                            .collect();
                        let adresse = actifs
                            .iter()
                            .find_map(|r| {
                                r.personne.adresse.clone().filter(|a| !a.trim().is_empty())
                            })
                            .unwrap_or_else(|| "Non renseignée".to_string());
                        let noms = actifs
                            .iter()
                            .map(|r| match &r.personne.telephone {
                                Some(t) if !t.trim().is_empty() => {
                                    format!("{} ({t})", r.personne.libelle())
                                }
                                _ => r.personne.libelle(),
                            })
                            .collect::<Vec<_>>()
                            .join(" ; ");
                        (adresse, noms)
                    }
                    Err(
                        EntDbError::Forbidden
                        | EntDbError::Refus(..)
                        | EntDbError::Domain(domain_eleve::DomainError::NotFound),
                    ) => ("Non accessible".to_string(), "Non accessible".to_string()),
                    // Une panne ne doit pas figer un registre incomplet.
                    Err(e) => return Err(e),
                }
            };
            lignes.push(RegistreLigneDto {
                eleve_id,
                nom,
                prenom,
                date_naissance,
                sexe,
                adresse,
                responsables,
                entree,
                sortie,
            });
        }

        let id = Uuid::new_v4();
        let nb = i32::try_from(lignes.len()).unwrap_or(i32::MAX);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_internat_registre (id, etablissement_id, au_date, produit_le, produit_par, nb_lignes) \
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(au_date)
        .bind(maintenant)
        .bind(actor)
        .bind(nb)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for l in &lignes {
            sqlx::query(
                "INSERT INTO ent_internat_registre_ligne (id, etablissement_id, registre_id, eleve_id, nom, prenom, \
                        date_naissance, sexe, adresse, responsables, entree, sortie) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(l.eleve_id)
            .bind(&l.nom)
            .bind(&l.prenom)
            .bind(l.date_naissance)
            .bind(&l.sexe)
            .bind(&l.adresse)
            .bind(&l.responsables)
            .bind(l.entree)
            .bind(l.sortie)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser_lecture_tx(&mut tx, etab, actor, "registre", None, None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(RegistreDetailDto {
            registre: RegistreInternesDto {
                id,
                au_date,
                produit_le: maintenant,
                nb_lignes: nb,
            },
            lignes,
        })
    }

    pub async fn lister_registres_internes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RegistreInternesDto>, EntDbError> {
        self.exiger_registre(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, NaiveDate, DateTime<Utc>, i32)> = sqlx::query_as(
            "SELECT id, au_date, produit_le, nb_lignes FROM ent_internat_registre \
              WHERE etablissement_id = $1 ORDER BY produit_le DESC LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, au_date, produit_le, nb_lignes)| RegistreInternesDto {
                id,
                au_date,
                produit_le,
                nb_lignes,
            })
            .collect())
    }

    pub async fn lire_registre_internes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RegistreDetailDto, EntDbError> {
        self.exiger_registre(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let tete: Option<(NaiveDate, DateTime<Utc>, i32)> = sqlx::query_as(
            "SELECT au_date, produit_le, nb_lignes FROM ent_internat_registre WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((au_date, produit_le, nb_lignes)) = tete else {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        type Ligne = (
            Uuid,
            String,
            String,
            Option<NaiveDate>,
            Option<String>,
            String,
            String,
            NaiveDate,
            Option<NaiveDate>,
        );
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT eleve_id, nom, prenom, date_naissance, sexe, adresse, responsables, entree, sortie \
               FROM ent_internat_registre_ligne WHERE etablissement_id = $1 AND registre_id = $2 \
              ORDER BY nom, prenom, entree",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_lecture_tx(&mut tx, etab, actor, "registre", None, None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        // Un élève protégé après la production : son adresse figée ne ressort plus.
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let proteges = self.eleves_proteges_parmi(etab, &ids).await?;
        Ok(RegistreDetailDto {
            registre: RegistreInternesDto {
                id,
                au_date,
                produit_le,
                nb_lignes,
            },
            lignes: l
                .into_iter()
                .map(
                    |(
                        eleve_id,
                        nom,
                        prenom,
                        date_naissance,
                        sexe,
                        adresse,
                        responsables,
                        entree,
                        sortie,
                    )| {
                        let (adresse, responsables) = if proteges.contains(&eleve_id) {
                            (
                                "Adresse protégée".to_string(),
                                "Voir la direction".to_string(),
                            )
                        } else {
                            (adresse, responsables)
                        };
                        RegistreLigneDto {
                            eleve_id,
                            nom,
                            prenom,
                            date_naissance,
                            sexe,
                            adresse,
                            responsables,
                            entree,
                            sortie,
                        }
                    },
                )
                .collect(),
        })
    }

    /// INT-232 : les mêmes agrégats pour un export, réservé à qui gère l'internat, et journalisé.
    #[allow(clippy::too_many_arguments)]
    pub async fn exporter_indicateurs_internat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<IndicateursInternatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer).await?;
        let i = self.indicateurs_internat_a(etab, actor, role, du, au).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        journaliser_lecture_tx(&mut tx, etab, actor, "listes", None, None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(i)
    }

    /// Indicateurs agrégés d'une période (INT-230, INT-231) : des comptes seulement.
    pub async fn indicateurs_internat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<IndicateursInternatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatLire)
            .await?;
        if au < du || (au - du).num_days() > PERIODE_MAX_JOURS {
            return Err(refus("période invalide (400 jours au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let internes: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT eleve_id) FROM ent_internat_sejour \
              WHERE etablissement_id = $1 AND du <= $2 AND (au IS NULL OR au >= $2)",
        )
        .bind(etab)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let lits: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM ent_internat_lit l \
               JOIN ent_internat_chambre c ON c.etablissement_id = l.etablissement_id AND c.id = l.chambre_id \
              WHERE l.etablissement_id = $1 AND c.actif AND c.etat = 'active' \
                AND NOT (l.neutralise_du IS NOT NULL AND l.neutralise_du <= $2 \
                         AND (l.neutralise_au IS NULL OR l.neutralise_au >= $2))",
        )
        .bind(etab)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let lits_occupes: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM ent_internat_affectation \
              WHERE etablissement_id = $1 AND debut <= $2 AND (fin IS NULL OR fin >= $2)",
        )
        .bind(etab)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (appels_ouverts, appels_valides): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE etat = 'valide') FROM ent_internat_appel \
              WHERE etablissement_id = $1 AND nuit BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let absences_constatees: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM ( \
                SELECT DISTINCT ON (eleve_id, nuit) marque FROM ent_internat_presence_fait \
                 WHERE etablissement_id = $1 AND appel_id IS NOT NULL AND nuit BETWEEN $2 AND $3 \
                 ORDER BY eleve_id, nuit, recu_le DESC, id DESC) d \
              WHERE d.marque = 'absent'",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (cas_ouverts, cas_clos, delai): (i64, i64, Option<f64>) = sqlx::query_as(
            "SELECT COUNT(*) FILTER (WHERE issue IS NULL), COUNT(*) FILTER (WHERE issue IS NOT NULL), \
                    (AVG(EXTRACT(EPOCH FROM (issue_le - ouvert_le)) / 60) \
                       FILTER (WHERE issue IS NOT NULL AND issue <> 'annule_erreur'))::float8 \
               FROM ent_internat_cas WHERE etablissement_id = $1 AND nuit BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (evenements, evenements_critiques): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE niveau = 'critique') FROM ent_internat_evenement \
              WHERE etablissement_id = $1 AND nuit BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Les lignes remplacées par une correction ne comptent pas ; les alertes réelles ne sont pas des exercices.
        let (exercices, exercices_de_nuit): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE x.de_nuit) FROM ent_internat_exercice x \
              WHERE x.etablissement_id = $1 AND x.type <> 'alerte_reelle' \
                AND x.a >= $2::date AND x.a < ($3::date + 1) \
                AND NOT EXISTS (SELECT 1 FROM ent_internat_exercice r \
                                 WHERE r.etablissement_id = x.etablissement_id AND r.remplace_id = x.id)",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(IndicateursInternatDto {
            du,
            au,
            internes,
            lits,
            lits_occupes,
            appels_ouverts,
            appels_valides,
            absences_constatees,
            cas_ouverts,
            cas_clos,
            delai_moyen_cloture_min: delai.map(|m| m.round() as i64),
            evenements,
            evenements_critiques,
            exercices,
            exercices_de_nuit,
        })
    }
}
