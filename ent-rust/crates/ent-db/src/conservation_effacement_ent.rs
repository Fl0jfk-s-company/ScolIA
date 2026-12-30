//! **Effacements réellement branchés** (socle 27, palier G12 ; RGP-157, RGP-158) : ce qu'une demande accordée peut effacer
//! dans la fiche d'un élève, ce qui doit rester et pourquoi, la préparation et la validation au guichet.
//!
//! Le périmètre est volontairement court : seulement des données dont l'établissement n'a plus l'obligation ni le besoin.
//! Le dossier scolaire, les bulletins, les absences, la discipline, la santé et l'argent se conservent (obligation légale ou
//! mission de service public, article 17.3 du RGPD) ; leur durée relève des règles de conservation, jamais de cet écran.

use crate::conservation_effacement::{ExecuteurEffacement, ObjetAEffacer, PortFuture};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::rgpd_effacement::{EffacementLigneDto, EffacementPropositionDto, EffacementVueDto};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Une donnée effaçable de la fiche d'un élève. `compter` lit ce qui reste à effacer (`$1` établissement, `$2` élève).
struct Genre {
    code: &'static str,
    categorie: &'static str,
    libelle: &'static str,
    effet: &'static str,
    compter: &'static str,
    effacer: &'static [&'static str],
}

const GENRES: &[Genre] = &[
    Genre {
        code: "eleve_photo",
        categorie: "vie.pratique",
        libelle: "Photos de l'élève",
        effet: "Toutes les photos, y compris celle du trombinoscope. L'élève apparaît ensuite sans photo.",
        compter: "SELECT count(*) FROM ent_eleve_photo WHERE etablissement_id = $1 AND eleve_id = $2",
        // Les fichiers eux-mêmes sont retirés du stockage par le balayage quotidien des objets sans fiche.
        effacer: &[
            "UPDATE ent_eleve SET photo_key = NULL, photo_id = NULL, updated_at = now() \
              WHERE etablissement_id = $1 AND id = $2 AND (photo_key IS NOT NULL OR photo_id IS NOT NULL)",
            "DELETE FROM ent_eleve_photo WHERE etablissement_id = $1 AND eleve_id = $2",
        ],
    },
    Genre {
        code: "eleve_coordonnees",
        categorie: "adm.coordonnee_retiree",
        libelle: "Anciennes coordonnées de l'élève",
        effet: "Adresses et numéros retirés ou refusés. Les coordonnées en service restent.",
        compter: "SELECT count(*) FROM ent_eleve_coordonnee \
                   WHERE etablissement_id = $1 AND eleve_id = $2 AND statut IN ('retiree', 'refusee')",
        effacer: &[
            "DELETE FROM ent_eleve_coordonnee_verification v USING ent_eleve_coordonnee c \
              WHERE v.etablissement_id = $1 AND v.eleve_id = $2 AND c.id = v.coordonnee_id AND c.etablissement_id = $1 \
                AND c.statut IN ('retiree', 'refusee')",
            "DELETE FROM ent_eleve_coordonnee \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND statut IN ('retiree', 'refusee')",
        ],
    },
    Genre {
        code: "eleve_notifications",
        categorie: "com.envoi",
        libelle: "Avis de la vie quotidienne déjà envoyés",
        effet: "Annonces, rendez-vous, agenda, devoirs et copies : notifications, e-mails et SMS qui parlent de l'élève. Les \
                avis d'absence, de santé, d'accueil, d'argent, de documents, de discipline et de droits restent.",
        compter: "SELECT (SELECT count(*) FROM ent_notification \
                           WHERE etablissement_id = $1 AND eleve_id = $2 AND ent_avis_effacable(kind)) \
                       + (SELECT count(*) FROM ent_mail_outbox \
                           WHERE etablissement_id = $1 AND eleve_id = $2 AND ent_avis_effacable(kind))",
        effacer: &[
            "DELETE FROM ent_mail_outbox WHERE etablissement_id = $1 AND eleve_id = $2 AND ent_avis_effacable(kind)",
            "DELETE FROM ent_push_outbox WHERE etablissement_id = $1 AND eleve_id = $2 AND ent_avis_effacable(kind)",
            "DELETE FROM ent_notification_envoi \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND ent_avis_effacable(kind)",
            "DELETE FROM ent_notification \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND ent_avis_effacable(kind)",
        ],
    },
    Genre {
        code: "eleve_devenir",
        categorie: "scol.dossier",
        libelle: "Devenir après le départ",
        effet: "Formation ou emploi déclaré après le départ, et accord pour être recontacté.",
        compter: "SELECT (SELECT count(*) FROM ent_ori_devenir WHERE etablissement_id = $1 AND eleve_id = $2 AND efface_le IS NULL) \
                       + (SELECT count(*) FROM ent_ori_consentement_ancien \
                           WHERE etablissement_id = $1 AND eleve_id = $2 AND retire_le IS NULL)",
        effacer: &[
            "UPDATE ent_ori_devenir SET situation = 'inconnue', formation = NULL, uai = NULL, efface_le = now(), modifie_le = now() \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND efface_le IS NULL",
            "UPDATE ent_ori_consentement_ancien SET retire_le = now() \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND retire_le IS NULL",
        ],
    },
];

/// Ce qui se conserve malgré la demande, et pourquoi (texte repris dans la réponse à la famille).
const CONSERVE: &[&str] = &[
    "Dossier scolaire, bulletins et décisions : mission d'enseignement, archives publiques.",
    "Absences et discipline : obligation scolaire et droits de la défense.",
    "Factures et paiements : obligation comptable (dix ans).",
    "Santé : durée fixée par les textes, sous la responsabilité du personnel de santé.",
    "Messages échangés : ils appartiennent aussi à leur autre correspondant.",
];

fn genre(code: &str) -> Option<&'static Genre> {
    GENRES.iter().find(|g| g.code == code)
}

pub struct ExecuteurEffacementEnt;

impl ExecuteurEffacement for ExecuteurEffacementEnt {
    fn effacer<'a>(
        &'a self,
        conn: &'a mut PgConnection,
        etab: Uuid,
        _categorie: &'a str,
        objet_type: &'a str,
        objet_id: Uuid,
    ) -> PortFuture<'a> {
        Box::pin(async move {
            let g = genre(objet_type).ok_or_else(|| "type inconnu".to_string())?;
            for q in g.effacer {
                sqlx::query(q)
                    .bind(etab)
                    .bind(objet_id)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| {
                        // Le message de la base peut citer une valeur : seul son code est gardé.
                        format!(
                            "{} : {}",
                            g.code,
                            e.as_database_error()
                                .and_then(|d| d.code())
                                .unwrap_or_default()
                        )
                    })?;
            }
            Ok(())
        })
    }
}

fn phrase_blocage(code: &str) -> &'static str {
    match code {
        "gele" => "Un gel protège les données de cet élève (recours, contentieux, signalement…). Rien ne s'efface avant sa levée.",
        "demande_ouverte" => "Une autre demande est ouverte pour cet élève. Terminez-la d'abord : elle peut porter sur ce qui serait effacé.",
        "executeur" => "L'effacement a échoué ; il sera repris automatiquement.",
        _ => "L'effacement n'est pas accordé pour cette demande.",
    }
}

impl PgEnt {
    /// Dossier d'effacement d'une demande (droit `droits.traiter`).
    pub async fn effacement_dossier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<EffacementVueDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::DroitsTraiter)
            .await?;
        let arbitre = self
            .a_action_etablissement(etab, acteur, role, Action::DroitsArbitrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let eleve = eleve_vise(&mut tx, etab, demande).await?;
        let Some(eleve) = eleve else {
            tx.commit().await?;
            return Ok(EffacementVueDto {
                blocage: Some("La demande ne vise pas un élève identifié : l'effacement se traite à la main, avec le délégué.".into()),
                ..Default::default()
            });
        };
        let blocage: Option<String> =
            sqlx::query_scalar("SELECT cons_effacement_blocage($1, $2, 'eleve', $3)")
                .bind(etab)
                .bind(demande)
                .bind(eleve)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let lignes = sqlx::query(
            "SELECT e.objet_type, e.etat, e.raison_code, e.execute_le, e.valide_le, e.annule_motif,
                    e.prepare_par_compte_id IS NOT DISTINCT FROM $3 AS par_moi,
                    (SELECT u.display_name FROM ent_user u WHERE u.id = e.prepare_par_compte_id) AS prepare_par,
                    (SELECT u.display_name FROM ent_user u WHERE u.id = e.valide_par_compte_id) AS valide_par
               FROM cons_effacement e WHERE e.etablissement_id = $1 AND e.demande_id = $2 ORDER BY e.cree_le, e.id",
        )
        .bind(etab)
        .bind(demande)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut vues = Vec::new();
        let mut occupes = Vec::new();
        for l in &lignes {
            let code: String = l.try_get("objet_type").map_err(db)?;
            let etat: String = l.try_get("etat").map_err(db)?;
            if matches!(etat.as_str(), "a_executer" | "echec") {
                occupes.push(code.clone());
            }
            let raison: Option<String> = l.try_get("raison_code").map_err(db)?;
            let motif: Option<String> = l.try_get("annule_motif").map_err(db)?;
            vues.push(EffacementLigneDto {
                libelle: genre(&code)
                    .map_or(code.as_str(), |g| g.libelle)
                    .to_string(),
                code,
                etat,
                raison: motif.or_else(|| raison.as_deref().map(|r| phrase_blocage(r).to_string())),
                prepare_par: l.try_get("prepare_par").map_err(db)?,
                prepare_par_moi: l.try_get("par_moi").map_err(db)?,
                valide_par: l.try_get("valide_par").map_err(db)?,
                valide_le: l.try_get("valide_le").map_err(db)?,
                execute_le: l.try_get("execute_le").map_err(db)?,
            });
        }
        let mut propositions = Vec::new();
        for g in GENRES {
            let nombre: i64 = sqlx::query_scalar(g.compter)
                .bind(etab)
                .bind(eleve)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if nombre > 0 && !occupes.iter().any(|c| c == g.code) {
                propositions.push(EffacementPropositionDto {
                    code: g.code.into(),
                    libelle: g.libelle.into(),
                    effet: g.effet.into(),
                    nombre,
                });
            }
        }
        tx.commit().await?;
        let a_valider = vues
            .iter()
            .any(|l| l.valide_le.is_none() && matches!(l.etat.as_str(), "a_executer" | "echec"));
        let prepare_par_moi = vues.iter().any(|l| {
            l.prepare_par_moi
                && l.valide_le.is_none()
                && matches!(l.etat.as_str(), "a_executer" | "echec")
        });
        Ok(EffacementVueDto {
            blocage: blocage.as_deref().map(|b| phrase_blocage(b).to_string()),
            propositions,
            peut_valider: a_valider && arbitre && !prepare_par_moi && blocage.is_none(),
            peut_annuler: !occupes.is_empty(),
            lignes: vues,
            conserve: CONSERVE.iter().map(|c| (*c).to_string()).collect(),
        })
    }

    /// Prépare l'effacement des données choisies (droit `droits.traiter`). Rien n'est effacé : une autre personne valide.
    pub async fn effacement_preparer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        codes: &[String],
    ) -> Result<EffacementVueDto, EntDbError> {
        let dossier = self.effacement_dossier(etab, acteur, role, demande).await?;
        if codes.is_empty() {
            return Err(EntDbError::SaisieInvalide(
                "choisissez au moins une donnée à effacer",
            ));
        }
        if dossier.blocage.is_some() {
            return Err(EntDbError::ConflitDossier(
                "cet effacement est bloqué : voir la raison sur la demande",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let eleve = eleve_vise(&mut tx, etab, demande)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        tx.commit().await?;
        let mut objets = Vec::new();
        for code in codes {
            let g = genre(code)
                .filter(|g| dossier.propositions.iter().any(|p| p.code == g.code))
                .ok_or(EntDbError::SaisieInvalide(
                    "cette donnée n'est pas à effacer",
                ))?;
            objets.push(ObjetAEffacer {
                categorie: g.categorie.into(),
                objet_type: g.code.into(),
                objet_id: eleve,
            });
        }
        self.planifier_effacements(etab, demande, objets, Some(acteur))
            .await?;
        self.effacement_dossier(etab, acteur, role, demande).await
    }

    /// Valide puis exécute aussitôt (droit `droits.arbitrer`, une autre personne que celle qui a préparé). Définitif.
    pub async fn effacement_valider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<EffacementVueDto, EntDbError> {
        self.conservation_valider_effacements(etab, acteur, role, demande)
            .await?;
        self.executer_effacements(etab, Some(demande), &ExecuteurEffacementEnt)
            .await?;
        self.effacement_dossier(etab, acteur, role, demande).await
    }

    /// Annule ce qui est préparé et pas encore effacé (droit `droits.traiter`, motif exigé).
    pub async fn effacement_annuler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        motif: &str,
    ) -> Result<EffacementVueDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::DroitsTraiter)
            .await?;
        let motif = motif.trim();
        if !(3..=500).contains(&motif.chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "motif : entre 3 et 500 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE cons_effacement SET etat = 'annule', annule_par_compte_id = $3, annule_motif = $4, raison_code = NULL, modifie_le = now()
              WHERE etablissement_id = $1 AND demande_id = $2 AND etat IN ('a_executer', 'echec')",
        )
        .bind(etab)
        .bind(demande)
        .bind(acteur)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::ConflitDossier("aucun effacement en attente"));
        }
        tx.commit().await?;
        self.effacement_dossier(etab, acteur, role, demande).await
    }
}

/// L'élève visé par la demande, s'il est identifié et existe dans l'établissement.
async fn eleve_vise(
    c: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    let (sujet_type, sujet): (String, Option<Uuid>) = sqlx::query_as(
        "SELECT d.sujet_type, e.id FROM rgp_demande d
           LEFT JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.sujet_id
          WHERE d.etablissement_id = $1 AND d.id = $2",
    )
    .bind(etab)
    .bind(demande)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(DomainError::NotFound))?;
    Ok(sujet.filter(|_| sujet_type == "eleve"))
}
