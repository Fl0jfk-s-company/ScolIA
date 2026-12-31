//! ADM-04 : décès d'un responsable ou d'un contact. En une transaction : plus aucune
//! sollicitation, liens clos à la date, messages d'inscription en file annulés. Rien n'est envoyé
//! à la famille. Les payeurs ne sont pas réécrits : ils sont signalés à la comptabilité.

use super::*;
use crate::tenant_tx::TenantTx;
use ent_types::dossier_deces::DecesPersonneDto;

impl PgEnt {
    pub async fn declarer_deces_personne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne_id: Uuid,
        date_deces: NaiveDate,
    ) -> Result<DecesPersonneDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.exiger_pas_de_conflit_personne(etab, actor, role, personne_id)
            .await?;
        if date_deces > today_utc() {
            return Err(invalide("la date du décès ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = personne_tx(&mut tx, etab, personne_id, true)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if p.fusionnee_dans.is_some() {
            return Err(EntDbError::ConflitDossier(
                "personne fusionnée dans une autre fiche",
            ));
        }
        // La fiche personne d'un élève majeur relève du décès de l'élève.
        let est_eleve: bool = sqlx::query_scalar(
            "SELECT eleve_id IS NOT NULL FROM ent_personne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if est_eleve {
            return Err(EntDbError::ConflitDossier(
                "cette fiche est celle d'un élève : enregistrez le décès depuis la fiche élève",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_personne_reserve
                (id, etablissement_id, personne_id, ne_pas_solliciter, ne_pas_solliciter_le,
                 ne_pas_solliciter_par, ne_pas_solliciter_confirme_le, ne_pas_solliciter_confirme_par,
                 decede_le, decede_declare_le, decede_declare_par)
             VALUES ($1,$2,$3,true,now(),$4,now(),$4,$5,now(),$4)
             ON CONFLICT (etablissement_id, personne_id) DO UPDATE SET
                ne_pas_solliciter = true,
                ne_pas_solliciter_le = COALESCE(ent_personne_reserve.ne_pas_solliciter_le, now()),
                ne_pas_solliciter_par = COALESCE(ent_personne_reserve.ne_pas_solliciter_par, $4),
                ne_pas_solliciter_confirme_le = now(), ne_pas_solliciter_confirme_par = $4,
                decede_le = $5, decede_declare_le = now(), decede_declare_par = $4,
                updated_at = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(personne_id)
        .bind(actor)
        .bind(date_deces)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_inscription_envoi SET statut = 'annule', derniere_erreur = 'annulé : décès'
              WHERE etablissement_id = $1 AND statut = 'a_envoyer' AND lower(destinataire) IN (
                    SELECT lower(email) FROM ent_personne WHERE etablissement_id = $1 AND id = $2 AND email IS NOT NULL
                    UNION
                    SELECT lower(email) FROM ent_inscription_responsable
                     WHERE etablissement_id = $1 AND personne_id = $2 AND email IS NOT NULL)",
        )
        .bind(etab)
        .bind(personne_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let clos: Vec<(Uuid, Uuid, bool)> = sqlx::query_as(
            "UPDATE ent_eleve_lien
                SET date_fin = GREATEST($3::date, COALESCE(date_debut, $3::date)), updated_at = now()
              WHERE etablissement_id = $1 AND personne_id = $2
                AND (date_fin IS NULL OR date_fin > $3)
             RETURNING id, eleve_id, est_payeur",
        )
        .bind(etab)
        .bind(personne_id)
        .bind(date_deces)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (lien_id, eleve_id, _) in &clos {
            let payload = json!({ "lien_id": lien_id, "personne_id": personne_id });
            journal_tx(
                &mut tx,
                etab,
                Some(*eleve_id),
                "lien_clos_deces",
                "Lien d'un responsable clos (décès)",
                payload.clone(),
                false,
                actor,
            )
            .await?;
            publier_tx(
                &mut tx,
                etab,
                types::PERSONNE_DECEDEE,
                AggregateKind::Eleve,
                *eleve_id,
                Some(*eleve_id),
                payload,
                actor,
            )
            .await?;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "personne_decedee",
            "Décès enregistré",
            json!({ "personne_id": personne_id }),
            false,
            actor,
        )
        .await?;
        let eleves: Vec<Uuid> = clos.iter().map(|c| c.1).collect();
        // Élèves qui n'ont plus aucun titulaire de l'autorité parentale : à traiter en priorité.
        let sans_titulaire: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e FROM unnest($3::uuid[]) AS e
              WHERE NOT EXISTS (SELECT 1 FROM ent_eleve_lien l
                                 WHERE l.etablissement_id = $1 AND l.eleve_id = e AND l.personne_id <> $2
                                   AND l.autorite_parentale AND l.suspendu_le IS NULL
                                   AND (l.date_fin IS NULL OR l.date_fin > $4))",
        )
        .bind(etab)
        .bind(personne_id)
        .bind(&eleves)
        .bind(date_deces)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(DecesPersonneDto {
            liens_clos: clos.len(),
            payeur_de: clos.iter().filter(|c| c.2).map(|c| c.1).collect(),
            sans_titulaire,
        })
    }
}
