//! I16 : données d'un candidat refusé ou parti, et trace des consultations d'un dossier.
//!
//! L'effacement ne touche **que** les dossiers sans élève (un élève inscrit garde son dossier scolaire) clos
//! sans suite depuis le délai réglé (`inscriptions.purge_non_aboutis_jours`, celui des pièces). Aperçu d'abord,
//! puis geste explicite de la direction. Un gel, une demande de droit ouverte ou un recours sans réponse
//! retiennent le dossier. Le dossier reste, anonymisé (statistiques) ; décisions et avis, en ajout seul,
//! gardent leur preuve sans plus porter de nom.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::inscriptions::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inscriptions::{commit, db};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::EnregistrerJournal;

const ETATS: [&str; 10] = [
    "refuse",
    "annule",
    "sans_suite",
    "retire",
    "desiste",
    "non_reinscription_famille",
    "non_reinscription_etablissement",
    "sans_reponse",
    "non_presente",
    "reaffecte",
];

const ACTION_CONSULTATION: &str = "dossier_inscription";

async fn delai_tx(conn: &mut PgConnection, etab: Uuid) -> Result<i64, EntDbError> {
    crate::structure_etab::structure::entier(conn, etab, "inscriptions.purge_non_aboutis_jours")
        .await
}

/// Ce qui retient un dossier, relu dans la transaction de l'effacement.
async fn retenue_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
) -> Result<Option<&'static str>, EntDbError> {
    let recours: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_inscription_recours
                         WHERE etablissement_id = $1 AND dossier_id = $2 AND repondu_le IS NULL)",
    )
    .bind(etab)
    .bind(dossier)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if recours {
        return Ok(Some("recours"));
    }
    let mut objets: Vec<(String, Uuid)> = vec![("dossier_inscription".into(), dossier)];
    let personnes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT personne_id FROM ent_inscription_responsable
          WHERE etablissement_id = $1 AND dossier_id = $2 AND personne_id IS NOT NULL",
    )
    .bind(etab)
    .bind(dossier)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    objets.extend(personnes.into_iter().map(|p| ("personne".to_string(), p)));
    for (kind, id) in objets {
        if let Some(r) =
            crate::conservation_moteur::blocage_sort_final(conn, etab, &kind, id).await?
        {
            return Ok(Some(r));
        }
    }
    Ok(None)
}

async fn echus_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    delai: i64,
) -> Result<Vec<(Uuid, String, String, DateTime<Utc>)>, EntDbError> {
    sqlx::query_as(
        "SELECT id, eleve_prenom || ' ' || upper(eleve_nom), etat, COALESCE(clos_le, updated_at)
           FROM ent_inscription_dossier
          WHERE etablissement_id = $1 AND eleve_id IS NULL AND efface_le IS NULL AND etat = ANY($2)
            AND COALESCE(clos_le, updated_at) <= now() - make_interval(days => $3::int)
          ORDER BY 4, id LIMIT 500",
    )
    .bind(etab)
    .bind(ETATS.iter().map(|s| (*s).to_string()).collect::<Vec<_>>())
    .bind(delai.clamp(0, 3650) as i32)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Anonymise un dossier et ce qui en dépend. La démarche (courriel du déposant) n'est anonymisée que
/// lorsqu'aucun autre de ses dossiers ne reste vivant.
///
/// Geste sans retour : les conditions sont relues dans l'écriture elle-même. `false` : le dossier a été rouvert,
/// admis ou déjà effacé entre-temps, rien n'est touché.
async fn effacer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
) -> Result<bool, EntDbError> {
    let pris: Option<(Option<Uuid>,)> = sqlx::query_as(
        "UPDATE ent_inscription_dossier
            SET eleve_prenom = 'Candidat', eleve_nom = 'effacé ' || left(id::text, 8),
                eleve_date_naissance = NULL, eleve_ine = NULL, eleve_lieu_naissance = NULL,
                cand_nom_usage = NULL, cand_prenoms = NULL, cand_naissance_commune = NULL,
                cand_naissance_pays = NULL, etablissement_origine = NULL,
                deposant_email = NULL, deposant_user_id = NULL, decision_motif = NULL,
                efface_le = now()
          WHERE etablissement_id = $1 AND id = $2
            AND eleve_id IS NULL AND efface_le IS NULL AND etat = ANY($3)
          RETURNING demarche_id",
    )
    .bind(etab)
    .bind(dossier)
    .bind(
        ETATS
            .iter()
            .map(|s| (*s).to_string())
            .collect::<Vec<_>>(),
    )
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((demarche,)) = pris else {
        return Ok(false);
    };
    for requete in [
        "UPDATE ent_inscription_responsable
            SET nom = 'Effacé', prenom = NULL, civilite = NULL, email = NULL, telephone = NULL, adresse = NULL,
                adresse_protegee = NULL, ne_pas_solliciter_ref = NULL, organisme = NULL, meme_foyer = true,
                personne_id = NULL
          WHERE etablissement_id = $1 AND dossier_id = $2",
        "UPDATE ent_inscription_suivi_dossier SET texte = NULL WHERE etablissement_id = $1 AND dossier_id = $2",
        "UPDATE ent_inscription_envoi
            SET destinataire = 'efface@invalid.invalid', sujet = 'Effacé', corps = 'Effacé',
                statut = CASE WHEN statut = 'a_envoyer' THEN 'annule' ELSE statut END
          WHERE etablissement_id = $1 AND dossier_id = $2",
        "DELETE FROM ent_inscription_invitation WHERE etablissement_id = $1 AND dossier_id = $2",
        "DELETE FROM ent_inscription_avis_externe WHERE etablissement_id = $1 AND dossier_id = $2",
        "DELETE FROM ent_inscription_contrat WHERE etablissement_id = $1 AND dossier_id = $2",
        "UPDATE ent_inscription_recours SET auteur = 'Effacé', objet = 'Effacé', reponse = 'Effacé'
          WHERE etablissement_id = $1 AND dossier_id = $2",
        "UPDATE ent_inscription_piece SET nom_fichier = NULL, motif_refus = NULL
          WHERE etablissement_id = $1 AND dossier_id = $2",
        "UPDATE ent_rdv_insc
            SET email = 'efface@invalid.invalid', responsable_nom = 'Effacé', telephone = NULL,
                eleve_prenom = 'Candidat', eleve_nom = 'effacé', eleve_naissance = NULL,
                etablissement_origine = NULL, note_interne = NULL, mot_famille = NULL
          WHERE etablissement_id = $1 AND dossier_id = $2",
    ] {
        sqlx::query(requete)
            .bind(etab)
            .bind(dossier)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    let Some(demarche) = demarche else {
        return Ok(true);
    };
    let reste: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_inscription_dossier
                         WHERE etablissement_id = $1 AND demarche_id = $2 AND efface_le IS NULL)",
    )
    .bind(etab)
    .bind(demarche)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if reste {
        return Ok(true);
    }
    for requete in [
        "UPDATE ent_inscription_declaration_responsable
            SET nom = 'Effacé', prenom = NULL, civilite = NULL, email = NULL, telephone = NULL, adresse = NULL,
                organisme = NULL, foyer_cle = 'A', personne_id = NULL, modifie_le = now()
          WHERE etablissement_id = $1 AND demarche_id = $2",
        "UPDATE ent_inscription_demarche SET deposant_email = NULL, deposant_user_id = NULL
          WHERE etablissement_id = $1 AND id = $2",
    ] {
        sqlx::query(requete)
            .bind(etab)
            .bind(demarche)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    Ok(true)
}

impl PgEnt {
    /// Aperçu (`effacer = false`) ou effacement des candidats non admis dont le délai est passé.
    /// `choisis` : les dossiers de l'aperçu que la direction confirme ; rien d'autre n'est touché.
    pub async fn effacement_candidats_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        effacer: bool,
        choisis: &[Uuid],
    ) -> Result<EffacementCandidatsDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsDecider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let delai = delai_tx(&mut tx, etab).await?;
        let echus = echus_tx(&mut tx, etab, delai).await?;
        let mut candidats = Vec::new();
        let mut effaces = 0;
        for (dossier_id, eleve, etat, clos_le) in echus {
            let retenu = retenue_tx(&mut tx, etab, dossier_id).await?;
            if effacer && retenu.is_none() && choisis.contains(&dossier_id) {
                if effacer_tx(&mut tx, etab, dossier_id).await? {
                    effaces += 1;
                }
                continue;
            }
            candidats.push(CandidatAEffacerDto {
                dossier_id,
                eleve,
                etat,
                clos_le,
                retenu: retenu.map(str::to_string),
            });
        }
        commit(tx).await?;
        if effaces > 0 {
            self.tracer_acces_sensible(
                etab,
                actor,
                role,
                None,
                "inscription",
                "effacement_candidats",
                &format!("Données de {effaces} candidat(s) non admis effacées"),
            )
            .await?;
        }
        Ok(EffacementCandidatsDto {
            delai_jours: delai,
            candidats,
            effaces,
        })
    }

    /// Trace la lecture d'un dossier par le personnel (avant de le rendre).
    pub(crate) async fn tracer_consultation_dossier(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
        eleve: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.enregistrer_journal_interne(EnregistrerJournal {
            etablissement_id: etab,
            eleve_id: eleve,
            domaine: "consultation".into(),
            action: ACTION_CONSULTATION.into(),
            libelle: "Dossier d'inscription consulté".into(),
            payload: json!({ "role": role, "dossier_id": dossier }),
            visible_famille: false,
            actor_user_id: Some(actor),
        })
        .await
        .map(|_| ())
    }

    /// Qui a consulté ce dossier (direction).
    pub async fn consultations_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<ConsultationDossierDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsDecider)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, dossier).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(DateTime<Utc>, Option<String>)> = sqlx::query_as(
            "SELECT j.created_at, u.email FROM ent_journal_modif j
               LEFT JOIN ent_user u ON u.id = j.actor_user_id
              WHERE j.etablissement_id = $1 AND j.domaine = 'consultation' AND j.action = $2
                AND j.payload->>'dossier_id' = $3
              ORDER BY j.created_at DESC LIMIT 200",
        )
        .bind(etab)
        .bind(ACTION_CONSULTATION)
        .bind(dossier.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(lignes
            .into_iter()
            .map(|(quand, qui)| ConsultationDossierDto {
                quand,
                qui: qui.unwrap_or_else(|| "compte supprimé".into()),
            })
            .collect())
    }
}
