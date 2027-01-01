//! INS-53 : sessions de tests d'admission. La convocation part aux familles quand la personne le demande (une fois par
//! candidat) ; la présence se note après ; le résultat se saisit comme un avis pédagogique, jamais comme une décision.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::inscriptions_tests::{CandidatTestDto, SessionTestBody, SessionTestDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inscriptions::{commit, conflit, db, introuvable, invalide, suivi_tx};
use crate::inscriptions_accords::nom_etablissement_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const CANDIDATS_MAX: usize = 500;

fn court(
    v: &Option<String>,
    max: usize,
    champ: &'static str,
) -> Result<Option<String>, EntDbError> {
    let v = v.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if v.is_some_and(|s| s.chars().count() > max) {
        return Err(invalide(champ));
    }
    Ok(v.map(str::to_string))
}

/// Ajoute des candidats : seuls les dossiers d'admission à l'étude de la campagne de la session sont acceptés.
async fn ajouter_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
    campagne: Uuid,
    dossiers: &[Uuid],
) -> Result<(), EntDbError> {
    if dossiers.len() > CANDIDATS_MAX {
        return Err(invalide("500 candidats au plus par session"));
    }
    for d in dossiers {
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inscription_dossier
                             WHERE etablissement_id = $1 AND id = $2 AND campagne_id = $3 AND nature = 'admission'
                               AND statut NOT IN ('brouillon', 'refuse', 'validee', 'desistement'))",
        )
        .bind(etab)
        .bind(d)
        .bind(campagne)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !ok {
            return Err(invalide(
                "un dossier choisi n'est pas une candidature à l'étude de cette campagne",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_inscription_session_candidat (id, etablissement_id, session_id, dossier_id)
             VALUES ($1,$2,$3,$4) ON CONFLICT (etablissement_id, session_id, dossier_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(session)
        .bind(d)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

async fn campagne_de_session_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar(
        "SELECT campagne_id FROM ent_inscription_session_test WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(session)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

impl PgEnt {
    pub async fn sessions_tests_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<Vec<SessionTestDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sessions: Vec<(Uuid, String, DateTime<Utc>, String, Option<String>, Option<String>)> =
            sqlx::query_as(
                "SELECT id, libelle, debut, lieu, surveillants, consignes FROM ent_inscription_session_test
                  WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY debut, libelle",
            )
            .bind(etab)
            .bind(campagne)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        // Un membre déporté d'un dossier ne le voit pas ici non plus.
        let candidats: Vec<(Uuid, Uuid, String, String, Option<String>, Vec<String>, Option<DateTime<Utc>>, Option<String>)> =
            sqlx::query_as(
                "SELECT c.session_id, d.id, d.eleve_nom, d.eleve_prenom, d.niveau_demande, d.besoins_annonces,
                        c.convoque_le, c.presence
                   FROM ent_inscription_session_candidat c
                   JOIN ent_inscription_session_test s
                     ON s.etablissement_id = c.etablissement_id AND s.id = c.session_id
                   JOIN ent_inscription_dossier d
                     ON d.etablissement_id = c.etablissement_id AND d.id = c.dossier_id
                  WHERE c.etablissement_id = $1 AND s.campagne_id = $2
                    AND NOT EXISTS (SELECT 1 FROM ent_inscription_deport x
                                     WHERE x.etablissement_id = c.etablissement_id AND x.dossier_id = c.dossier_id
                                       AND x.membre_id = $3)
                  ORDER BY d.eleve_nom, d.eleve_prenom, d.id",
            )
            .bind(etab)
            .bind(campagne)
            .bind(actor)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        commit(tx).await?;
        Ok(sessions
            .into_iter()
            .map(|s| SessionTestDto {
                id: s.0,
                libelle: s.1,
                debut: s.2,
                lieu: s.3,
                surveillants: s.4,
                consignes: s.5,
                candidats: candidats
                    .iter()
                    .filter(|c| c.0 == s.0)
                    .map(|c| CandidatTestDto {
                        dossier_id: c.1,
                        eleve_nom: c.2.clone(),
                        eleve_prenom: c.3.clone(),
                        niveau: c.4.clone(),
                        besoins: c.5.clone(),
                        convoque_le: c.6,
                        presence: c.7.clone(),
                    })
                    .collect(),
            })
            .collect())
    }

    pub async fn creer_session_test_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        b: &SessionTestBody,
    ) -> Result<Vec<SessionTestDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let libelle = court(
            &Some(b.libelle.clone()),
            200,
            "libellé : 200 caractères au plus",
        )?
        .ok_or_else(|| invalide("le libellé est obligatoire"))?;
        let lieu = court(&Some(b.lieu.clone()), 200, "lieu : 200 caractères au plus")?
            .ok_or_else(|| invalide("le lieu est obligatoire"))?;
        let surveillants = court(
            &b.surveillants,
            500,
            "surveillants : 500 caractères au plus",
        )?;
        let consignes = court(&b.consignes, 2000, "consignes : 2000 caractères au plus")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nature: Option<String> = sqlx::query_scalar(
            "SELECT nature FROM ent_inscription_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if nature.ok_or_else(introuvable)? != "admission" {
            return Err(conflit("les tests concernent les admissions"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_inscription_session_test
                (id, etablissement_id, campagne_id, libelle, debut, lieu, surveillants, consignes, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(campagne)
        .bind(libelle)
        .bind(b.debut)
        .bind(lieu)
        .bind(surveillants)
        .bind(consignes)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        ajouter_tx(&mut tx, etab, id, campagne, &b.dossiers).await?;
        commit(tx).await?;
        self.sessions_tests_for_actor(etab, actor, role, campagne)
            .await
    }

    pub async fn ajouter_candidats_test_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session: Uuid,
        dossiers: &[Uuid],
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne = campagne_de_session_tx(&mut tx, etab, session).await?;
        ajouter_tx(&mut tx, etab, session, campagne, dossiers).await?;
        commit(tx).await
    }

    /// Envoie la convocation aux candidats qui ne l'ont pas encore reçue ; renvoie leur nombre.
    pub async fn convoquer_session_test_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<u32, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        campagne_de_session_tx(&mut tx, etab, session).await?;
        let (libelle, debut, lieu, consignes): (String, DateTime<Utc>, String, Option<String>) =
            sqlx::query_as(
                "SELECT libelle, debut, lieu, consignes FROM ent_inscription_session_test
              WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(session)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let quand: String = sqlx::query_scalar(
            "SELECT to_char($2::timestamptz AT TIME ZONE COALESCE(
                        (SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris'),
                    'DD/MM/YYYY à HH24:MI')",
        )
        .bind(etab)
        .bind(debut)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let etablissement = nom_etablissement_tx(&mut tx, etab).await?;
        let cibles: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT d.id, d.eleve_prenom, d.deposant_email
               FROM ent_inscription_session_candidat c
               JOIN ent_inscription_dossier d ON d.etablissement_id = c.etablissement_id AND d.id = c.dossier_id
              WHERE c.etablissement_id = $1 AND c.session_id = $2 AND c.convoque_le IS NULL
                AND d.statut NOT IN ('brouillon', 'refuse', 'desistement')",
        )
        .bind(etab)
        .bind(session)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut envoyees = 0_u32;
        for (dossier, prenom, email) in cibles {
            // Sans adresse (dossier saisi au guichet) : le candidat reste à convoquer par un autre moyen.
            let Some(email) = email else { continue };
            let consignes = consignes
                .as_deref()
                .map(|c| format!("\n{c}\n"))
                .unwrap_or_default();
            sqlx::query(
                "INSERT INTO ent_inscription_envoi
                    (id, etablissement_id, dossier_id, cle, kind, destinataire, sujet, corps)
                 VALUES ($1,$2,$3,$4,'information',$5,$6,$7)
                 ON CONFLICT (etablissement_id, cle) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(dossier)
            .bind(format!("test:{session}:{dossier}"))
            .bind(email)
            .bind(format!("Convocation : {libelle}"))
            .bind(format!(
                "Bonjour,\n\n{prenom} est convoqué(e) à : {libelle}, le {quand}, {lieu}.\n{consignes}\n{etablissement}\n"
            ))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_inscription_session_candidat SET convoque_le = now()
                  WHERE etablissement_id = $1 AND session_id = $2 AND dossier_id = $3",
            )
            .bind(etab)
            .bind(session)
            .bind(dossier)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            suivi_tx(
                &mut tx,
                etab,
                dossier,
                "commentaire",
                None,
                Some("Convocation aux tests envoyée"),
                true,
                Some(actor),
            )
            .await?;
            envoyees += 1;
        }
        commit(tx).await?;
        Ok(envoyees)
    }

    pub async fn noter_presence_test_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session: Uuid,
        dossier: Uuid,
        presence: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        if presence.is_some_and(|p| p != "present" && p != "absent") {
            return Err(invalide("présence : present ou absent"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_inscription_session_candidat SET presence = $4
              WHERE etablissement_id = $1 AND session_id = $2 AND dossier_id = $3",
        )
        .bind(etab)
        .bind(session)
        .bind(dossier)
        .bind(presence)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        commit(tx).await
    }
}
