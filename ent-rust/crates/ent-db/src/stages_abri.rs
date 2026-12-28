//! Socle 39 (stages), lot ST3a : **mise à l'abri** (`39_STAGES.md` §32, STG-330 à STG-333, R-SG28).
//!
//! Un signalement protégé de l'élève (violence, harcèlement, discrimination, danger imputé à l'organisme) coupe dans
//! la même transaction tout ce que l'organisme reçoit ou voit pour ce stage : lien du tuteur (et donc absences,
//! échanges, évaluation, attestation), liens de signature, envois de liens, relances et courriels. La direction peut
//! aussi la déclencher. Rien n'est révoqué : la levée par la direction rétablit les accès.
//!
//! **Tout nouvel envoi ou accès destiné à l'organisme doit consulter [`abri_actif`].** Le seul message qui passe est le
//! message neutre, sans motif, qu'un humain de la direction envoie.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::stages_abri::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_st1::{evenement, fin, introuvable, tenant};
use crate::stages_st1b::charger;

type R<T> = Result<T, EntDbError>;

const EV_ABRI: &str = "stages.mise_a_l_abri";
const EV_ABRI_LEVEE: &str = "stages.mise_a_l_abri_levee";

/// Refus neutre : il ne dit rien du signalement à qui n'a pas à le connaître.
pub(crate) fn refus_abri() -> EntDbError {
    EntDbError::Refus(
        RefusMetier::Conflit,
        "les envois à l'organisme sont suspendus pour ce stage : voyez la direction",
    )
}

/// L'organisme est-il tenu à l'écart de ce stage ?
pub(crate) async fn abri_actif(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<bool> {
    let (actif,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_stage_mise_a_l_abri
                         WHERE etablissement_id = $1 AND stage_id = $2 AND levee_le IS NULL)",
    )
    .bind(etab)
    .bind(stage)
    .fetch_one(conn)
    .await
    .map_err(ecriture)?;
    Ok(actif)
}

/// Coupe les accès de l'organisme. Sans effet si c'est déjà fait. `par` : `None` quand c'est le signalement lui-même.
pub(crate) async fn mettre_a_l_abri_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    par: Option<Uuid>,
    signalement: Option<Uuid>,
) -> R<()> {
    let r = sqlx::query(
        "INSERT INTO ent_stage_mise_a_l_abri (id, etablissement_id, stage_id, signalement_id, declenchee_par)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (etablissement_id, stage_id) WHERE levee_le IS NULL DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(stage)
    .bind(signalement)
    .bind(par)
    .execute(&mut *conn)
    .await
    .map_err(ecriture)?;
    if r.rows_affected() == 1 {
        // Sans contenu : ni motif, ni signalement, ni élève.
        evenement(
            conn,
            etab,
            EV_ABRI,
            stage,
            par.unwrap_or_else(Uuid::nil),
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
    }
    Ok(())
}

async fn reglages(conn: &mut PgConnection, etab: Uuid) -> R<ReglagesAbriDto> {
    let l: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT numero_national, astreinte_courriel, astreinte_telephone
           FROM ent_stage_abri_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    Ok(match l {
        Some((numero_national, astreinte_courriel, astreinte_telephone)) => ReglagesAbriDto {
            numero_national,
            astreinte_courriel,
            astreinte_telephone,
        },
        None => ReglagesAbriDto {
            numero_national: NUMEROS_NATIONAUX[0].0.to_string(),
            astreinte_courriel: None,
            astreinte_telephone: None,
        },
    })
}

/// La phrase d'urgence montrée à l'élève, avec le numéro choisi par l'établissement.
pub(crate) async fn message_urgence(conn: &mut PgConnection, etab: Uuid) -> R<String> {
    let r = reglages(conn, etab).await?;
    let usage = NUMEROS_NATIONAUX
        .iter()
        .find(|(n, _)| *n == r.numero_national)
        .map_or("", |(_, u)| *u);
    let mut m = format!(
        "En cas de danger immédiat, appelez le 17 ou le 112. Vous pouvez aussi appeler le {} ({usage}), gratuit et confidentiel.",
        r.numero_national
    );
    if let Some(t) = r.astreinte_telephone {
        m.push_str(&format!(" Astreinte de l'établissement : {t}."));
    }
    Ok(m)
}

/// Les adresses de l'organisme pour ce stage : tuteur et représentant.
async fn contacts_organisme(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<Vec<String>> {
    let l: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT k.email FROM ent_stage s
           JOIN ent_entreprise_contact k ON k.etablissement_id = s.etablissement_id
            AND k.id IN (s.tuteur_contact_id, s.signataire_contact_id)
          WHERE s.etablissement_id = $1 AND s.id = $2 AND k.actif AND k.email LIKE '%@%'
          ORDER BY k.email",
    )
    .bind(etab)
    .bind(stage)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.into_iter().map(|x| x.0).collect())
}

/// Le message neutre : aucun motif, aucune allusion à un signalement.
fn message_neutre(eleve: &str, ecole: &str) -> (String, String) {
    (
        format!("Stage de {eleve} : suivi en ligne suspendu"),
        format!(
            "Bonjour,\n\nLe suivi en ligne du stage de {eleve} est suspendu jusqu'à nouvel avis : les liens reçus ne s'ouvrent plus. Pour toute question, merci de vous adresser à la direction de l'établissement.\n\n{ecole}\n"
        ),
    )
}

impl PgEnt {
    async fn est_direction_stages(&self, a: &Acteur<'_>) -> R<bool> {
        self.a_action_etablissement(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::StagesParametrer,
        )
        .await
    }

    /// Adresses prévenues en plus du référent d'un signalement protégé : la direction et l'astreinte.
    pub(crate) async fn adresses_abri(&self, etab: Uuid) -> R<Vec<String>> {
        let mut tx = tenant(self.pool(), etab).await?;
        let direction = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::StagesParametrer)
            .await?;
        let l: Vec<(String,)> =
            sqlx::query_as("SELECT email FROM ent_user WHERE id = ANY($1) AND email LIKE '%@%'")
                .bind(&direction)
                .fetch_all(&mut *tx)
                .await
                .map_err(ecriture)?;
        let r = reglages(&mut tx, etab).await?;
        fin(tx).await?;
        let mut v: Vec<String> = l.into_iter().map(|x| x.0).collect();
        v.extend(r.astreinte_courriel);
        Ok(v)
    }

    /// Lecture : référent et direction seulement.
    pub async fn abri_stage_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<AbriStageDto> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.valider {
            return Err(EntDbError::Forbidden);
        }
        let peut_agir = self.est_direction_stages(a).await?;
        let etab = a.etablissement_id;
        let ecole = self.nom_etablissement_document(etab).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let fiche = charger(&mut tx, etab, stage).await?;
        let eleve = format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom);
        let (message_sujet, message_texte) = message_neutre(&eleve, &ecole);
        let destinataires = contacts_organisme(&mut tx, etab, stage).await?;
        let l = sqlx::query(
            "SELECT declenchee_le, declenchee_par, prevenu_le, prevenu_canal, levee_le, levee_motif
               FROM ent_stage_mise_a_l_abri
              WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY declenchee_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let mut dto = AbriStageDto {
            message_sujet,
            message_texte,
            destinataires,
            peut_agir,
            ..Default::default()
        };
        if let Some(r) = l {
            let levee: Option<DateTime<Utc>> = r.get("levee_le");
            dto.actif = levee.is_none();
            dto.declenche_le = Some(r.get("declenchee_le"));
            dto.automatique = r.get::<Option<Uuid>, _>("declenchee_par").is_none();
            dto.levee_le = levee;
            dto.levee_motif = r.get("levee_motif");
            dto.prevenu_le = r.get("prevenu_le");
            dto.prevenu_par = r.get("prevenu_canal");
        }
        Ok(dto)
    }

    /// STG-330, geste de la direction (le signalement protégé le fait seul).
    pub async fn declencher_abri_stage_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<()> {
        if !self.est_direction_stages(a).await? {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        // Vérifie que le dossier existe dans cet établissement.
        charger(&mut tx, etab, stage).await?;
        mettre_a_l_abri_tx(&mut tx, etab, stage, Some(a.user_id), None).await?;
        fin(tx).await
    }

    /// STG-332 : un humain de la direction prévient l'organisme, sans motif.
    pub async fn prevenir_organisme_abri_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: PrevenirOrganismeBody,
    ) -> R<()> {
        if !self.est_direction_stages(a).await? {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let ecole = self.nom_etablissement_document(etab).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let fiche = charger(&mut tx, etab, stage).await?;
        if !abri_actif(&mut tx, etab, stage).await? {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "aucune mise à l'abri n'est en cours pour ce stage",
            ));
        }
        let destinataires = contacts_organisme(&mut tx, etab, stage).await?;
        fin(tx).await?;
        if b.par_courriel {
            if destinataires.is_empty() {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "l'organisme n'a pas d'adresse électronique : prévenez-le par téléphone",
                ));
            }
            let eleve = format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom);
            let (sujet, texte) = message_neutre(&eleve, &ecole);
            let mut partis = 0;
            for adresse in &destinataires {
                if self
                    .courriel(adresse, &sujet, texte.clone(), Vec::new())
                    .await
                {
                    partis += 1;
                }
            }
            if partis == 0 {
                return Err(EntDbError::EnvoiImpossible);
            }
        }
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query(
            "UPDATE ent_stage_mise_a_l_abri SET prevenu_le = now(), prevenu_par = $3, prevenu_canal = $4
              WHERE etablissement_id = $1 AND stage_id = $2 AND levee_le IS NULL",
        )
        .bind(etab)
        .bind(stage)
        .bind(a.user_id)
        .bind(if b.par_courriel { "courriel" } else { "autre" })
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await
    }

    /// CSG-64 : la direction lève, avec un motif interne. Les liens non expirés redeviennent utilisables.
    pub async fn lever_abri_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: LeverAbriBody,
    ) -> R<()> {
        if !self.est_direction_stages(a).await? {
            return Err(EntDbError::Forbidden);
        }
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 500 {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "dites pourquoi vous rétablissez les accès (500 caractères au plus)",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_mise_a_l_abri SET levee_le = now(), levee_par = $3, levee_motif = $4
              WHERE etablissement_id = $1 AND stage_id = $2 AND levee_le IS NULL",
        )
        .bind(etab)
        .bind(stage)
        .bind(a.user_id)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(introuvable());
        }
        evenement(
            &mut tx,
            etab,
            EV_ABRI_LEVEE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    pub async fn reglages_abri_for_actor(&self, a: &Acteur<'_>) -> R<ReglagesAbriDto> {
        if !self.est_direction_stages(a).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), a.etablissement_id).await?;
        let r = reglages(&mut tx, a.etablissement_id).await?;
        fin(tx).await?;
        Ok(r)
    }

    pub async fn modifier_reglages_abri_for_actor(
        &self,
        a: &Acteur<'_>,
        b: ReglagesAbriDto,
    ) -> R<ReglagesAbriDto> {
        if !self.est_direction_stages(a).await? {
            return Err(EntDbError::Forbidden);
        }
        let refus = |m: &'static str| EntDbError::Refus(RefusMetier::Invalide, m);
        if !NUMEROS_NATIONAUX
            .iter()
            .any(|(n, _)| *n == b.numero_national)
        {
            return Err(refus("numéro national inconnu"));
        }
        let net = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let courriel = net(b.astreinte_courriel);
        if courriel
            .as_ref()
            .is_some_and(|c| !c.contains('@') || c.chars().count() > 254)
        {
            return Err(refus("adresse d'astreinte invalide"));
        }
        let telephone = net(b.astreinte_telephone);
        if telephone.as_ref().is_some_and(|t| t.chars().count() > 30) {
            return Err(refus("numéro d'astreinte trop long"));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_stage_abri_reglage
                (id, etablissement_id, numero_national, astreinte_courriel, astreinte_telephone, modifie_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id) DO UPDATE SET numero_national = $3, astreinte_courriel = $4,
                astreinte_telephone = $5, modifie_par = $6, maj_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&b.numero_national)
        .bind(&courriel)
        .bind(&telephone)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let r = reglages(&mut tx, etab).await?;
        fin(tx).await?;
        Ok(r)
    }
}
