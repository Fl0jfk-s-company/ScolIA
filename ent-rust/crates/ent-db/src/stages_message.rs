//! Socle 39, STG-232 : un même message aux tuteurs de tous les stages signés d'une période. Chaque tuteur ne reçoit qu'un
//! envoi ; les stages mis à l'abri sont exclus (R-SG28). Le texte est saisi et confirmé par une personne.

use ent_auth::Action;
use uuid::Uuid;

use crate::ref_commun::Acteur;
use crate::service::{PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_st1::{fin, introuvable, tenant};

#[derive(Debug, Clone, serde::Serialize)]
pub struct EnvoiGroupe {
    pub envoyes: usize,
    /// Tuteurs sans adresse ou dont le courriel n'est pas parti.
    pub non_envoyes: usize,
}

impl PgEnt {
    pub async fn stages_message_tuteurs_for_actor(
        &self,
        a: &Acteur<'_>,
        periode: Uuid,
        objet: &str,
        texte: &str,
    ) -> Result<EnvoiGroupe, crate::service::EntDbError> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPeriodesGerer)
            .await?;
        let (objet, texte) = (objet.trim(), texte.trim());
        if objet.is_empty()
            || objet.chars().count() > 160
            || texte.is_empty()
            || texte.chars().count() > 4000
        {
            return Err(crate::sante_s1::refus(
                RefusMetier::Invalide,
                "Indiquez un objet (160 caractères) et un message (4 000 caractères).",
            ));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT true FROM ent_stage_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .unwrap_or(false);
        if !existe {
            return Err(introuvable());
        }
        // Une adresse n'est servie qu'une fois, même quand deux contacts la partagent ; sans adresse, chacun est compté.
        let tuteurs: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT ON (1) COALESCE(lower(NULLIF(btrim(c.email), '')), c.id::text), NULLIF(btrim(c.email), '') FROM ent_stage s
               JOIN ent_entreprise_contact c ON c.etablissement_id = s.etablissement_id AND c.id = s.tuteur_contact_id AND c.actif
              WHERE s.etablissement_id = $1 AND s.periode_id = $2 AND s.etat IN ('signe', 'en_cours')
                AND NOT EXISTS (SELECT 1 FROM ent_stage_mise_a_l_abri ab WHERE ab.etablissement_id = s.etablissement_id AND ab.stage_id = s.id AND ab.levee_le IS NULL)
              ORDER BY 1")
            .bind(etab).bind(periode).fetch_all(&mut *tx).await.map_err(ecriture)?;
        if tuteurs.is_empty() {
            return Err(crate::sante_s1::refus(
                RefusMetier::Conflit,
                "Aucun tuteur à prévenir : aucun stage signé sur cette période.",
            ));
        }
        // Double clic, page relancée pendant un envoi long : le même message ne repart pas dans l'heure.
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_stage_message WHERE etablissement_id = $1 AND periode_id = $2 AND objet = $3 AND texte = $4
                              AND destinataires > 0 AND cree_le > now() - interval '1 hour')")
            .bind(etab).bind(periode).bind(objet).bind(texte).fetch_one(&mut *tx).await.map_err(ecriture)?;
        if deja {
            return Err(crate::sante_s1::refus(
                RefusMetier::Conflit,
                "Ce message vient déjà d'être envoyé aux tuteurs de cette période.",
            ));
        }
        // La trace précède l'envoi ; le nombre est ensuite ramené à ce qui est vraiment parti.
        let trace = Uuid::new_v4();
        let prevus = tuteurs
            .iter()
            .filter(|(_, a)| a.as_deref().is_some_and(|x| x.contains('@')))
            .count();
        sqlx::query("INSERT INTO ent_stage_message (id, etablissement_id, periode_id, objet, texte, destinataires, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(trace).bind(etab).bind(periode).bind(objet).bind(texte).bind(prevus as i32).bind(a.user_id)
            .execute(&mut *tx).await.map_err(ecriture)?;
        fin(tx).await?;
        let ecole = self.nom_etablissement_document(etab).await?;
        let corps = format!("Bonjour,\n\n{texte}\n\n{ecole}\n");
        let mut envoyes = 0;
        for (_, adresse) in &tuteurs {
            if let Some(adresse) = adresse.as_deref().filter(|x| x.contains('@')) {
                if self
                    .courriel(adresse, objet, corps.clone(), Vec::new())
                    .await
                {
                    envoyes += 1;
                }
            }
        }
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_stage_message SET destinataires = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(trace).bind(envoyes as i32)
            .execute(&mut *tx).await.map_err(ecriture)?;
        fin(tx).await?;
        Ok(EnvoiGroupe {
            envoyes,
            non_envoyes: tuteurs.len() - envoyes,
        })
    }
}
