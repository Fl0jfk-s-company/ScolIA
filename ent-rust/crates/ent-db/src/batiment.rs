//! Échéances réglementaires du bâtiment (I-026, migration 7041). L'application **ne dit jamais « conforme »** : elle
//! dit ce qui a été saisi et quand. Un passage ne se modifie pas (ajout seul) : on le corrige par un nouveau.

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Tableau};
use ent_types::batiment::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::batiment_modeles::{modele, MODELES};
use crate::materiel_m1::InterventionSaisie;
use crate::personnels::{conflit, db, introuvable, invalide};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages_prestataires::ligne_propre;

const PIECES_MAX: i64 = 30;

fn texte_opt(s: &Option<String>, max: usize) -> Result<Option<String>, EntDbError> {
    let Some(s) = s else { return Ok(None) };
    let s = s.trim();
    if s.chars().count() > max {
        return Err(invalide("Texte trop long."));
    }
    Ok((!s.is_empty()).then(|| s.to_string()))
}

fn texte_court(s: &str, max: usize) -> Result<String, EntDbError> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(invalide("Libellé vide ou trop long."));
    }
    Ok(t.to_string())
}

const SELECT_CONTROLE: &str = "SELECT c.id, c.batiment_id, b.libelle AS batiment_libelle,
        COALESCE(b.ferme_le <= ent_aujourdhui_etab($1), false) AS batiment_ferme, c.famille, c.libelle, c.modele_code,
        c.periodicite_mois, c.prochaine_le, c.rappel_jours, c.responsable_user_id,
        (SELECT trim(concat(p.prenom, ' ', p.nom)) FROM ent_personne p
          WHERE p.etablissement_id = c.etablissement_id AND p.user_id = c.responsable_user_id
            AND p.fusionnee_dans IS NULL LIMIT 1) AS responsable_nom,
        c.prestataire_libelle, c.reference_texte, c.cg_contrat_id, c.actif, c.version,
        (SELECT count(*) FROM ent_bat_reserve r JOIN ent_bat_passage pa
            ON pa.etablissement_id = r.etablissement_id AND pa.id = r.passage_id
          WHERE r.etablissement_id = c.etablissement_id AND pa.controle_id = c.id AND r.etat = 'ouverte') AS reserves
   FROM ent_bat_controle c
   LEFT JOIN ent_batiment b ON b.etablissement_id = c.etablissement_id AND b.id = c.batiment_id
  WHERE c.etablissement_id = $1 AND ($2::uuid IS NULL OR c.id = $2)
  ORDER BY c.prochaine_le NULLS LAST, lower(c.libelle), c.id";

async fn controles_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
    jour: NaiveDate,
) -> Result<Vec<ControleDto>, EntDbError> {
    let lignes = sqlx::query(SELECT_CONTROLE)
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(|r| {
            let prochaine: Option<NaiveDate> = r.get("prochaine_le");
            let rappel: i32 = r.get("rappel_jours");
            ControleDto {
                id: r.get("id"),
                batiment_id: r.get("batiment_id"),
                batiment_libelle: r.get("batiment_libelle"),
                batiment_ferme: r.get("batiment_ferme"),
                famille: r.get("famille"),
                libelle: r.get("libelle"),
                modele_code: r.get("modele_code"),
                periodicite_mois: r.get("periodicite_mois"),
                prochaine_le: prochaine,
                rappel_jours: rappel,
                responsable_user_id: r.get("responsable_user_id"),
                responsable_nom: r.get("responsable_nom"),
                prestataire: r.get("prestataire_libelle"),
                reference_texte: r.get("reference_texte"),
                cg_contrat_id: r.get("cg_contrat_id"),
                actif: r.get("actif"),
                version: r.get("version"),
                etat: etat_controle(prochaine, rappel, jour).to_string(),
                reserves_ouvertes: r.get("reserves"),
            }
        })
        .collect())
}

async fn controle_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    jour: NaiveDate,
) -> Result<ControleDto, EntDbError> {
    controles_tx(conn, etab, Some(id), jour)
        .await?
        .pop()
        .ok_or_else(introuvable)
}

/// Personnes en poste : seules elles peuvent porter un contrôle.
async fn personnels_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<ChoixDto>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT p.user_id, trim(concat(p.prenom, ' ', p.nom)) FROM ent_agent a
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id IS NOT NULL AND a.fusionne_dans_agent_id IS NULL
            AND p.fusionnee_dans IS NULL AND ent_agent_etat(a.etablissement_id, a.id, $2) = 'actif'
          ORDER BY lower(p.nom), lower(COALESCE(p.prenom, ''))",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, libelle)| ChoixDto { id, libelle })
        .collect())
}

/// Contrôles de la saisie : bâtiment, contrat et responsable de cet établissement.
async fn verifier_saisie(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    c: &ControleBody,
) -> Result<(), EntDbError> {
    if !FAMILLES.iter().any(|(f, _)| *f == c.famille) {
        return Err(invalide("Famille de contrôle inconnue."));
    }
    if c.periodicite_mois.is_some_and(|m| !(1..=600).contains(&m)) {
        return Err(invalide("Périodicité entre 1 et 600 mois."));
    }
    if !(0..=365).contains(&c.rappel_jours) {
        return Err(invalide("Rappel entre 0 et 365 jours."));
    }
    for (id, table) in [
        (c.batiment_id, "ent_batiment"),
        (c.cg_contrat_id, "ent_cg_contrat"),
    ] {
        let Some(id) = id else { continue };
        let vu: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM {table} WHERE etablissement_id = $1 AND id = $2)"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !vu {
            return Err(introuvable());
        }
    }
    if let Some(r) = c.responsable_user_id {
        if !personnels_tx(conn, etab, jour)
            .await?
            .iter()
            .any(|p| p.id == r)
        {
            return Err(invalide(
                "La personne responsable doit être un membre du personnel en poste.",
            ));
        }
    }
    Ok(())
}

impl PgEnt {
    async fn bat_exiger(&self, a: &Acteur<'_>, action: Action) -> Result<NaiveDate, EntDbError> {
        if !self
            .a_action_etablissement(a.etablissement_id, a.user_id, a.role, action)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.aujourdhui_etablissement(a.etablissement_id).await
    }

    async fn bat_peut_gerer(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        self.a_action_etablissement(a.etablissement_id, a.user_id, a.role, Action::BatimentGerer)
            .await
    }

    pub async fn batiment_tableau_for_actor(
        &self,
        a: &Acteur<'_>,
        etat: Option<&str>,
        batiment: Option<Uuid>,
    ) -> Result<BatimentTableauDto, EntDbError> {
        let jour = self.bat_exiger(a, Action::BatimentLire).await?;
        let peut_gerer = self.bat_peut_gerer(a).await?;
        let etab = a.etablissement_id;
        // Onglet « Contrats » : seulement avec le droit comptable, sinon absent (jamais une erreur).
        let contrats = match self
            .cg_contrats_a_echoir_a(
                etab,
                a.user_id,
                a.role,
                365,
                jour.and_hms_opt(12, 0, 0).unwrap_or_default().and_utc(),
            )
            .await
        {
            Ok(l) => Some(
                l.into_iter()
                    .map(|c| ContratEcheanceDto {
                        id: c.id,
                        objet: c.objet,
                        date_fin: c.date_fin,
                        date_limite_resiliation: c.date_limite_resiliation,
                        reconduction_tacite: c.reconduction_tacite,
                    })
                    .collect(),
            ),
            Err(EntDbError::Forbidden) => None,
            Err(e) => return Err(e),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let controles = controles_tx(&mut tx, etab, None, jour)
            .await?
            .into_iter()
            .filter(|c| batiment.is_none_or(|b| c.batiment_id == Some(b)))
            .filter(|c| match etat {
                None | Some("") => true,
                Some("reserves") => c.reserves_ouvertes > 0,
                Some(e) => c.actif && c.etat == e,
            })
            .collect();
        let batiments: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_batiment WHERE etablissement_id = $1 ORDER BY lower(libelle), id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let personnels = if peut_gerer {
            personnels_tx(&mut tx, etab, jour).await?
        } else {
            Vec::new()
        };
        // R-BAT4 : exercices levés pas encore reportés au registre (heures et comptes seulement, aucun élève).
        let exercices: Vec<(Uuid, NaiveDate, String)> = sqlx::query_as(
            "SELECT al.id, ent_aujourdhui_etab($1, al.declenchee_le), al.kind FROM ent_accueil_alerte al
              WHERE al.etablissement_id = $1 AND al.exercice AND al.levee_le IS NOT NULL
                AND al.declenchee_le > now() - interval '400 days'
                AND NOT EXISTS (SELECT 1 FROM ent_bat_passage p
                                 WHERE p.etablissement_id = al.etablissement_id AND p.alerte_id = al.id)
              ORDER BY al.declenchee_le DESC LIMIT 10",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(BatimentTableauDto {
            aujourdhui: jour,
            peut_gerer,
            controles,
            batiments: batiments
                .into_iter()
                .map(|(id, libelle)| ChoixDto { id, libelle })
                .collect(),
            personnels,
            exercices: exercices
                .into_iter()
                .map(|(alerte_id, jour, genre)| ExerciceAReprendreDto {
                    alerte_id,
                    jour,
                    genre,
                })
                .collect(),
            contrats,
        })
    }

    pub async fn batiment_controle_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ControleDetailDto, EntDbError> {
        let jour = self.bat_exiger(a, Action::BatimentLire).await?;
        let peut_gerer = self.bat_peut_gerer(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let controle = controle_tx(&mut tx, etab, id, jour).await?;
        let passages = passages_tx(&mut tx, etab, Some(id), None, None).await?;
        let pieces = sqlx::query(
            "SELECT id, passage_id, nom, taille FROM ent_bat_piece
              WHERE etablissement_id = $1 AND controle_id = $2 AND retire_le IS NULL ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| PieceDto {
            id: r.get(0),
            passage_id: r.get(1),
            nom: r.get(2),
            taille: r.get(3),
        })
        .collect();
        tx.commit().await.map_err(db)?;
        Ok(ControleDetailDto {
            controle,
            peut_gerer,
            passages: passages.into_iter().map(|p| p.1).collect(),
            pieces,
        })
    }

    pub async fn batiment_creer_for_actor(
        &self,
        a: &Acteur<'_>,
        c: &ControleBody,
    ) -> Result<ControleDto, EntDbError> {
        let jour = self.bat_exiger(a, Action::BatimentGerer).await?;
        let etab = a.etablissement_id;
        let libelle = texte_court(&c.libelle, 160)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verifier_saisie(&mut tx, etab, jour, c).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bat_controle (id, etablissement_id, batiment_id, famille, libelle, periodicite_mois,
                 prochaine_le, rappel_jours, responsable_user_id, prestataire_libelle, cg_contrat_id, reference_texte,
                 actif, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(id)
        .bind(etab)
        .bind(c.batiment_id)
        .bind(&c.famille)
        .bind(&libelle)
        .bind(c.periodicite_mois)
        .bind(c.prochaine_le)
        .bind(c.rappel_jours)
        .bind(c.responsable_user_id)
        .bind(texte_opt(&c.prestataire, 160)?)
        .bind(c.cg_contrat_id)
        .bind(texte_opt(&c.reference_texte, 300)?)
        .bind(c.actif)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = controle_tx(&mut tx, etab, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// R-BAT5 : on désactive (`actif = false`), on ne supprime pas. Version lue obligatoire.
    pub async fn batiment_modifier_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        c: &ControleBody,
    ) -> Result<ControleDto, EntDbError> {
        let jour = self.bat_exiger(a, Action::BatimentGerer).await?;
        let etab = a.etablissement_id;
        let libelle = texte_court(&c.libelle, 160)?;
        let version = c
            .version
            .ok_or_else(|| invalide("Version lue manquante."))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        controle_tx(&mut tx, etab, id, jour).await?;
        verifier_saisie(&mut tx, etab, jour, c).await?;
        let n = sqlx::query(
            "UPDATE ent_bat_controle SET batiment_id = $3, famille = $4, libelle = $5, periodicite_mois = $6,
                 prochaine_le = $7, rappel_jours = $8, responsable_user_id = $9, prestataire_libelle = $10,
                 cg_contrat_id = $11, reference_texte = $12, actif = $13, version = version + 1, maj_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND version = $14",
        )
        .bind(etab)
        .bind(id)
        .bind(c.batiment_id)
        .bind(&c.famille)
        .bind(&libelle)
        .bind(c.periodicite_mois)
        .bind(c.prochaine_le)
        .bind(c.rappel_jours)
        .bind(c.responsable_user_id)
        .bind(texte_opt(&c.prestataire, 160)?)
        .bind(c.cg_contrat_id)
        .bind(texte_opt(&c.reference_texte, 300)?)
        .bind(c.actif)
        .bind(version)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "Ce contrôle a été modifié entre-temps : rechargez la page.",
            ));
        }
        let r = controle_tx(&mut tx, etab, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn batiment_modeles_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<ModeleControleDto>, EntDbError> {
        self.bat_exiger(a, Action::BatimentGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let deja: Vec<String> = sqlx::query_scalar(
            "SELECT modele_code FROM ent_bat_controle WHERE etablissement_id = $1 AND modele_code IS NOT NULL",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(MODELES
            .iter()
            .map(|m| ModeleControleDto {
                code: m.code.into(),
                famille: m.famille.into(),
                libelle: m.libelle.into(),
                periodicite_mois: m.periodicite_mois,
                equipement: m.equipement.map(Into::into),
                deja: deja.iter().any(|c| c == m.code),
            })
            .collect())
    }

    /// Les modèles cochés deviennent des contrôles « à dater » ; les appliquer deux fois ne crée aucun doublon.
    pub async fn batiment_appliquer_modeles_for_actor(
        &self,
        a: &Acteur<'_>,
        codes: &[String],
    ) -> Result<Vec<ModeleControleDto>, EntDbError> {
        self.bat_exiger(a, Action::BatimentGerer).await?;
        let choisis: Vec<_> = codes
            .iter()
            .map(|c| modele(c).ok_or_else(|| invalide("Modèle inconnu.")))
            .collect::<Result<_, _>>()?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        for m in choisis {
            sqlx::query(
                "INSERT INTO ent_bat_controle (id, etablissement_id, famille, modele_code, libelle, periodicite_mois, cree_par)
                 SELECT $1,$2,$3,$4,$5,$6,$7
                  WHERE NOT EXISTS (SELECT 1 FROM ent_bat_controle WHERE etablissement_id = $2 AND modele_code = $4)",
            )
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(m.famille)
            .bind(m.code)
            .bind(m.libelle)
            .bind(m.periodicite_mois)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.batiment_modeles_for_actor(a).await
    }

    /// « C'est fait » : le passage est ajouté, la prochaine date calculée (ou choisie) et la tâche se ferme.
    pub async fn batiment_passage_for_actor(
        &self,
        a: &Acteur<'_>,
        controle: Uuid,
        p: &PassageBody,
    ) -> Result<ControleDetailDto, EntDbError> {
        let jour = self.bat_exiger(a, Action::BatimentGerer).await?;
        let etab = a.etablissement_id;
        if !RESULTATS.iter().any(|(r, _)| *r == p.resultat) {
            return Err(invalide("Résultat inconnu."));
        }
        if p.fait_le > jour {
            return Err(invalide(
                "Un passage se note une fois fait : la date est dans le futur.",
            ));
        }
        if p.reserves.len() > 50 {
            return Err(invalide("50 réserves au plus par passage."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = controle_tx(&mut tx, etab, controle, jour).await?;
        sqlx::query(
            "SELECT 1 FROM ent_bat_controle WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(controle)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(al) = p.alerte_id {
            let exercice: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_accueil_alerte WHERE etablissement_id = $1 AND id = $2
                                 AND exercice AND levee_le IS NOT NULL)",
            )
            .bind(etab)
            .bind(al)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !exercice || c.famille != "exercice" {
                return Err(invalide(
                    "Seul un exercice terminé se reporte sur un contrôle d'exercice.",
                ));
            }
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_bat_passage WHERE etablissement_id = $1 AND controle_id = $2 AND alerte_id = $3)",
            )
            .bind(etab)
            .bind(controle)
            .bind(al)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja {
                return Err(conflit("Cet exercice est déjà au registre."));
            }
        }
        // Vrai si la prochaine date affichée vient du passage que l'on corrige.
        let mut date_a_reprendre = false;
        if let Some(prec) = p.corrige_passage_id {
            let calculee: Option<Option<NaiveDate>> = sqlx::query_scalar(
                "SELECT prochaine_calculee FROM ent_bat_passage WHERE etablissement_id = $1 AND controle_id = $2 AND id = $3",
            )
            .bind(etab)
            .bind(controle)
            .bind(prec)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            date_a_reprendre = calculee.ok_or_else(introuvable)? == c.prochaine_le;
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_bat_passage WHERE etablissement_id = $1 AND corrige_passage_id = $2)",
            )
            .bind(etab)
            .bind(prec)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja {
                return Err(conflit(
                    "Ce passage est déjà corrigé : corrigez le plus récent.",
                ));
            }
        }
        let prochaine = p
            .prochaine_le
            .or_else(|| prochaine_echeance(p.fait_le, c.periodicite_mois));
        if prochaine.is_some_and(|d| d <= p.fait_le) {
            return Err(invalide(
                "La prochaine date doit suivre la date du passage.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bat_passage (id, etablissement_id, controle_id, fait_le, resultat, intervenant,
                 observations, prochaine_calculee, alerte_id, corrige_passage_id, saisi_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(controle)
        .bind(p.fait_le)
        .bind(&p.resultat)
        .bind(texte_opt(&p.intervenant, 160)?)
        .bind(texte_opt(&p.observations, 2000)?)
        .bind(prochaine)
        .bind(p.alerte_id)
        .bind(p.corrige_passage_id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for r in &p.reserves {
            sqlx::query(
                "INSERT INTO ent_bat_reserve (id, etablissement_id, passage_id, libelle, a_lever_le)
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(texte_court(&r.libelle, 300)?)
            .bind(r.a_lever_le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Les réserves encore ouvertes du passage corrigé passent sur le nouveau, avec leur demande d'intervention.
        if let Some(prec) = p.corrige_passage_id {
            sqlx::query(
                "UPDATE ent_bat_reserve SET passage_id = $3
                  WHERE etablissement_id = $1 AND passage_id = $2 AND etat = 'ouverte'",
            )
            .bind(etab)
            .bind(prec)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Un passage saisi après coup (plus ancien que le dernier) ne recule pas la prochaine date. Un passage corrigé
        // ne compte plus : la date vient alors du dernier passage encore valable.
        let (dernier, prochaine): (Uuid, Option<NaiveDate>) = sqlx::query_as(
            "SELECT p.id, p.prochaine_calculee FROM ent_bat_passage p
              WHERE p.etablissement_id = $1 AND p.controle_id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_bat_passage q
                                 WHERE q.etablissement_id = p.etablissement_id AND q.corrige_passage_id = p.id)
              ORDER BY p.fait_le DESC, p.cree_le DESC, p.id = $3 DESC LIMIT 1",
        )
        .bind(etab)
        .bind(controle)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if dernier == id || date_a_reprendre {
            sqlx::query(
                "UPDATE ent_bat_controle SET prochaine_le = $3, version = version + 1, maj_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(controle)
            .bind(prochaine)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.batiment_controle_for_actor(a, controle).await
    }

    async fn bat_reserve(
        &self,
        etab: Uuid,
        reserve: Uuid,
    ) -> Result<(Uuid, String, String, Option<Uuid>, Option<String>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query_as(
            "SELECT p.controle_id, r.libelle, r.etat, r.intervention_id, b.libelle
               FROM ent_bat_reserve r
               JOIN ent_bat_passage p ON p.etablissement_id = r.etablissement_id AND p.id = r.passage_id
               JOIN ent_bat_controle c ON c.etablissement_id = p.etablissement_id AND c.id = p.controle_id
               LEFT JOIN ent_batiment b ON b.etablissement_id = c.etablissement_id AND b.id = c.batiment_id
              WHERE r.etablissement_id = $1 AND r.id = $2",
        )
        .bind(etab)
        .bind(reserve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        r.ok_or_else(introuvable)
    }

    pub async fn batiment_lever_for_actor(
        &self,
        a: &Acteur<'_>,
        reserve: Uuid,
    ) -> Result<ControleDetailDto, EntDbError> {
        let jour = self.bat_exiger(a, Action::BatimentGerer).await?;
        let (controle, _, etat, _, _) = self.bat_reserve(a.etablissement_id, reserve).await?;
        if etat != "ouverte" {
            return Err(conflit("Cette réserve est déjà levée."));
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_bat_reserve SET etat = 'levee', levee_le = $3, levee_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouverte'",
        )
        .bind(a.etablissement_id)
        .bind(reserve)
        .bind(jour)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.batiment_controle_for_actor(a, controle).await
    }

    /// Une réserve peut ouvrir une demande d'intervention (socle 44).
    pub async fn batiment_intervention_for_actor(
        &self,
        a: &Acteur<'_>,
        reserve: Uuid,
    ) -> Result<ControleDetailDto, EntDbError> {
        self.bat_exiger(a, Action::BatimentGerer).await?;
        let (controle, libelle, etat, deja, batiment) =
            self.bat_reserve(a.etablissement_id, reserve).await?;
        if etat != "ouverte" || deja.is_some() {
            return Err(conflit("Cette réserve a déjà une suite."));
        }
        let i = self
            .materiel_intervention_ouvrir(
                a,
                InterventionSaisie {
                    bien_id: None,
                    lieu_libelle: Some(ligne_propre(
                        batiment.as_deref().unwrap_or("Bâtiment"),
                        120,
                    )),
                    nature: "securite".into(),
                    urgence: None,
                    description: libelle,
                },
            )
            .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_bat_reserve SET intervention_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(reserve)
            .bind(i.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.batiment_controle_for_actor(a, controle).await
    }

    /// R-BAT6 : PDF ou image, type vérifié avant écriture.
    pub async fn batiment_piece_ajouter_for_actor(
        &self,
        a: &Acteur<'_>,
        controle: Uuid,
        passage: Option<Uuid>,
        nom: &str,
        mime: Option<&str>,
        contenu: &[u8],
    ) -> Result<ControleDetailDto, EntDbError> {
        let jour = self.bat_exiger(a, Action::BatimentGerer).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        controle_tx(&mut tx, etab, controle, jour).await?;
        if let Some(p) = passage {
            let vu: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_bat_passage WHERE etablissement_id = $1 AND controle_id = $2 AND id = $3)",
            )
            .bind(etab)
            .bind(controle)
            .bind(p)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !vu {
                return Err(introuvable());
            }
        }
        let v = self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, mime, contenu)
            .map_err(|_| {
                invalide(
                    "Fichier refusé : type non autorisé, contenu illisible ou taille dépassée.",
                )
            })?;
        if v.mime != "application/pdf" && !v.mime.starts_with("image/") {
            return Err(invalide("Un PDF ou une image seulement."));
        }
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_bat_piece WHERE etablissement_id = $1 AND controle_id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(controle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= PIECES_MAX {
            return Err(conflit("30 fichiers au plus par contrôle."));
        }
        let piece = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, "batiment_pieces", piece, v.extension);
        let info = self.objet_put(&cle, contenu).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(v.mime)).await?;
        sqlx::query(
            "INSERT INTO ent_bat_piece (id, etablissement_id, controle_id, passage_id, cle_objet, nom, mime, taille,
                 sha256, ajoute_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(piece)
        .bind(etab)
        .bind(controle)
        .bind(passage)
        .bind(&cle)
        .bind(ligne_propre(&v.nom, 200))
        .bind(v.mime)
        .bind(i32::try_from(contenu.len()).map_err(|_| invalide("Fichier trop grand."))?)
        .bind(&info.sha256)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.batiment_controle_for_actor(a, controle).await
    }

    /// Retrait daté : le fichier n'est jamais effacé.
    pub async fn batiment_piece_retirer_for_actor(
        &self,
        a: &Acteur<'_>,
        piece: Uuid,
    ) -> Result<ControleDetailDto, EntDbError> {
        self.bat_exiger(a, Action::BatimentGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let controle: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_bat_piece SET retire_le = now(), retire_par_user_id = $3
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL RETURNING controle_id",
        )
        .bind(a.etablissement_id)
        .bind(piece)
        .bind(a.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.batiment_controle_for_actor(a, controle.ok_or_else(introuvable)?)
            .await
    }

    pub async fn batiment_piece_lire_for_actor(
        &self,
        a: &Acteur<'_>,
        piece: Uuid,
    ) -> Result<(String, String, Vec<u8>), EntDbError> {
        self.bat_exiger(a, Action::BatimentLire).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let r: Option<(String, String, String, String)> = sqlx::query_as(
            "SELECT cle_objet, nom, mime, sha256 FROM ent_bat_piece
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(piece)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (cle, nom, mime, sha) = r.ok_or_else(introuvable)?;
        let octets = self
            .lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha))
            .await?;
        Ok((nom, mime, octets))
    }

    /// Registre daté, à montrer à la commission de sécurité. Période de 5 ans au plus.
    pub async fn batiment_registre_pdf_for_actor(
        &self,
        a: &Acteur<'_>,
        du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<Vec<u8>, EntDbError> {
        let jour = self.bat_exiger(a, Action::BatimentLire).await?;
        let au = au.unwrap_or(jour);
        let du = du.unwrap_or(au - Duration::days(365));
        if du > au || (au - du).num_days() > 366 * 5 {
            return Err(invalide("Période incorrecte (5 ans au plus)."));
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let passages = passages_tx(&mut tx, a.etablissement_id, None, Some(du), Some(au)).await?;
        let etab_nom: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(nom_usage, nom_officiel) FROM ent_etablissement_profil WHERE etablissement_id = $1",
        )
        .bind(a.etablissement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let etab_nom = etab_nom.unwrap_or_else(|| "Établissement".into());
        let f = |d: NaiveDate| d.format("%d/%m/%Y").to_string();
        let mut d = Document::new(Meta {
            titre: "Registre des contrôles du bâtiment".into(),
            auteur: etab_nom.clone(),
            creation: None,
        })
        .avec_en_tete(&format!("{etab_nom} — Registre des contrôles du bâtiment"))
        .avec_pied(&format!(
            "Édité le {} d'après les saisies de l'établissement",
            f(jour)
        ));
        d.titre("Registre des contrôles du bâtiment");
        d.paragraphe(&format!("Passages du {} au {}.", f(du), f(au)));
        if passages.is_empty() {
            d.paragraphe("Aucun passage saisi sur la période.");
        } else {
            let mut t = Tableau::new(vec![
                Colonne::new("Date", 1.2, Align::Gauche),
                Colonne::new("Contrôle", 3.0, Align::Gauche),
                Colonne::new("Résultat saisi", 2.0, Align::Gauche),
                Colonne::new("Intervenant", 1.8, Align::Gauche),
                Colonne::new("Réserves et observations", 3.0, Align::Gauche),
            ]);
            for (controle, p) in passages {
                let mut notes: Vec<String> = p
                    .reserves
                    .iter()
                    .map(|r| match r.levee_le {
                        Some(l) => format!("{} (levée le {})", r.libelle, f(l)),
                        None => format!("{} (ouverte)", r.libelle),
                    })
                    .collect();
                if let Some(o) = &p.observations {
                    notes.push(o.clone());
                }
                if p.corrige_passage_id.is_some() {
                    notes.push("Corrige un passage précédent".into());
                }
                if p.corrige {
                    notes.push("Saisie corrigée depuis".into());
                }
                t.lignes.push(Ligne::new(vec![
                    f(p.fait_le),
                    controle,
                    libelle_de(RESULTATS, &p.resultat).to_string(),
                    p.intervenant.clone().unwrap_or_default(),
                    notes.join(" ; "),
                ]));
            }
            d.tableau(&t);
        }
        Ok(d.octets())
    }
}

/// Passages (du plus récent au plus ancien) avec leurs réserves, et le libellé du contrôle.
async fn passages_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    controle: Option<Uuid>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
) -> Result<Vec<(String, PassageDto)>, EntDbError> {
    let l = sqlx::query(
        "SELECT p.id, p.fait_le, p.resultat, p.intervenant, p.observations, p.prochaine_calculee, p.alerte_id,
                p.corrige_passage_id, c.libelle,
                EXISTS (SELECT 1 FROM ent_bat_passage q
                         WHERE q.etablissement_id = p.etablissement_id AND q.corrige_passage_id = p.id)
           FROM ent_bat_passage p
           JOIN ent_bat_controle c ON c.etablissement_id = p.etablissement_id AND c.id = p.controle_id
          WHERE p.etablissement_id = $1 AND ($2::uuid IS NULL OR p.controle_id = $2)
            AND ($3::date IS NULL OR p.fait_le >= $3) AND ($4::date IS NULL OR p.fait_le <= $4)
          ORDER BY p.fait_le DESC, p.cree_le DESC, p.id LIMIT 2000",
    )
    .bind(etab)
    .bind(controle)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: Vec<Uuid> = l.iter().map(|r| r.get(0)).collect();
    let reserves = sqlx::query(
        "SELECT id, passage_id, libelle, a_lever_le, etat, levee_le, intervention_id FROM ent_bat_reserve
          WHERE etablissement_id = $1 AND passage_id = ANY($2) ORDER BY a_lever_le NULLS LAST, cree_le, id",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| {
            let id: Uuid = r.get(0);
            let p = PassageDto {
                id,
                fait_le: r.get(1),
                resultat: r.get(2),
                intervenant: r.get(3),
                observations: r.get(4),
                prochaine_calculee: r.get(5),
                alerte_id: r.get(6),
                corrige_passage_id: r.get(7),
                corrige: r.get(9),
                reserves: reserves
                    .iter()
                    .filter(|x| x.get::<Uuid, _>(1) == id)
                    .map(|x| ReserveDto {
                        id: x.get(0),
                        libelle: x.get(2),
                        a_lever_le: x.get(3),
                        etat: x.get(4),
                        levee_le: x.get(5),
                        intervention_id: x.get(6),
                    })
                    .collect(),
            };
            (r.get(8), p)
        })
        .collect())
}
