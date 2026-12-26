//! Socle 42, lot VE-A3 : la direction est **prévenue** quand un désaccord entre responsables attend sa décision
//! (déclaré par la gestion ou posé par un responsable depuis son espace famille), et la tâche « À faire » suit l'état.
//!
//! * une seule voie : `notif_modules::notifier_comptes` (message dans l'ENT, puis e-mail et push selon les préférences) ;
//! * destinataires **calculés** depuis les droits effectifs (`voyages.autoriser`, délégations comprises), jamais saisis ;
//! * texte **neutre** : ni élève, ni responsable, ni sortie (écran verrouillé, boîte partagée ; R-SV18) ; la cause et
//!   l'auteur du désaccord ne se lisent que dans l'écran de la direction ;
//! * la personne qui a elle-même déclaré le désaccord (direction agissant pour la famille) n'est pas prévenue de son propre geste ;
//! * idempotent : la clé métier porte le participant et le rang de la déclaration ; un rejeu n'envoie rien de plus ;
//! * la tâche (`voyages.desaccord_a_decider`) est relue à la source dans la même transaction : ouverte à la pose, fermée à la
//!   décision (ou quand la sortie ou le participant n'est plus concerné).

use chrono::Utc;
use ent_auth::Action;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::afaire::MotifClotureAfaire;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};

const NATURE_TACHE: &str = "voyages.desaccord_a_decider";

impl PgEnt {
    /// À appeler dans la transaction du fait. `pose` : le désaccord vient d'être posé (prévenir la direction) ; sinon il vient
    /// d'être tranché (seule la tâche est refermée). Rend le nombre d'envois externes planifiés.
    pub(crate) async fn voyage_desaccord_apres_fait(
        &self,
        conn: &mut PgConnection,
        a: &Acteur<'_>,
        participant: Uuid,
        pose: bool,
    ) -> Result<usize, EntDbError> {
        let maintenant = Utc::now();
        crate::afaire_service::resynchroniser_objet(
            conn,
            a.etablissement_id,
            NATURE_TACHE,
            participant,
            MotifClotureAfaire::SansObjet,
            Some(a.user_id),
            maintenant,
        )
        .await?;
        if !pose {
            return Ok(0);
        }
        // Rang de la déclaration : une nouvelle déclaration après une décision est un fait distinct.
        let rang: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sortie_exigence_fait f
               JOIN ent_sortie_exigence x ON x.etablissement_id = f.etablissement_id AND x.id = f.exigence_id
              WHERE x.etablissement_id = $1 AND x.participant_id = $2 AND x.code = 'desaccord_titulaire'
                AND f.type = 'declaration_desaccord'",
        )
        .bind(a.etablissement_id)
        .bind(participant)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let comptes: Vec<Uuid> = self
            .porteurs_du_droit_conn(conn, a.etablissement_id, Action::VoyagesAutoriser)
            .await?
            .into_iter()
            .filter(|u| *u != a.user_id)
            .collect();
        let avis = Avis {
            etablissement_id: a.etablissement_id,
            kind: "voyages.desaccord_a_decider",
            titre: "Un désaccord entre responsables attend votre décision",
            corps: "Une sortie ou un voyage a un désaccord entre responsables à trancher. Il figure dans « À faire » ; \
                    les détails sont dans l'écran de la sortie.",
            eleve_id: None,
            objet_id: participant,
            cle: format!("voyages:desaccord:{participant}:{rang}"),
        };
        notifier_comptes(conn, &avis, &comptes).await
    }
}
