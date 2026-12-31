//! INT-201 : récapitulatif hebdomadaire envoyé aux familles, le jour du bilan à partir de 17 h, des sorties de
//! l'internat prévues dans les sept jours suivants (absences annoncées, permissions, sorties de groupe). Rien à
//! signaler : aucun envoi. Un seul envoi par élève, destinataire et semaine.

use super::avis::comptes_famille_tx;
use super::*;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};

impl PgEnt {
    pub async fn internat_recap_familles_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let parametres = crate::internat_hebergement::parametres_tx(&mut tx, etab).await?;
        if !parametres.recap_hebdo_familles {
            return Ok(0);
        }
        let jour = jour_local_tx(&mut tx, etab, maintenant).await?;
        let (iso, heure): (i32, i32) = sqlx::query_as(
            "SELECT EXTRACT(ISODOW FROM $2::timestamptz AT TIME ZONE ent_internat_fuseau($1))::int,
                    EXTRACT(HOUR FROM $2::timestamptz AT TIME ZONE ent_internat_fuseau($1))::int",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if iso != i32::from(parametres.jour_bilan) || heure < 17 {
            return Ok(0);
        }
        let lignes: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "WITH f AS (SELECT $2::date + 1 AS du, $2::date + 7 AS au),
                  s AS (
                    SELECT a.eleve_id, a.du_nuit AS jour,
                           'absence annoncée du ' || to_char(a.du_nuit, 'DD/MM') || ' au ' || to_char(a.au_nuit, 'DD/MM') AS texte
                      FROM ent_internat_absence a, f
                     WHERE a.etablissement_id = $1 AND a.statut IN ('annoncee', 'acceptee')
                       AND a.du_nuit <= f.au AND a.au_nuit >= f.du
                    UNION ALL
                    SELECT p.eleve_id, p.nuit,
                           'permission le ' || to_char(p.nuit, 'DD/MM') || ' jusqu''à ' || to_char(p.jusqu_a, 'HH24\"h\"MI')
                      FROM ent_internat_permission p, f
                     WHERE p.etablissement_id = $1 AND p.annulee_le IS NULL AND p.nuit BETWEEN f.du AND f.au
                    UNION ALL
                    SELECT sp.eleve_id, (g.debut AT TIME ZONE ent_internat_fuseau($1))::date,
                           'sortie « ' || g.titre || ' » le ' || to_char(g.debut AT TIME ZONE ent_internat_fuseau($1), 'DD/MM \"à\" HH24\"h\"MI')
                      FROM ent_internat_sortie_groupe g
                      JOIN ent_internat_sortie_groupe_participant sp
                        ON sp.etablissement_id = g.etablissement_id AND sp.sortie_groupe_id = g.id, f
                     WHERE g.etablissement_id = $1 AND g.statut = 'acceptee' AND sp.etat IN ('autorise', 'parti', 'rentre')
                       AND (g.debut AT TIME ZONE ent_internat_fuseau($1))::date BETWEEN f.du AND f.au
                  )
             SELECT eleve_id, md5(eleve_id::text || $2::text)::uuid,
                    string_agg(texte, ' ; ' ORDER BY jour, texte)
               FROM s GROUP BY eleve_id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (eleve, source, texte) in lignes {
            let corps = format!("Internat, les sept prochains jours : {texte}.");
            for user in comptes_famille_tx(&mut tx, etab, eleve, jour).await? {
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: user,
                        kind: "internat.recap_hebdomadaire",
                        titre: "Internat : sorties de la semaine",
                        corps: &corps,
                        eleve_id: Some(eleve),
                        notification_id: None,
                        source_type: "evenement",
                        source_id: source,
                        cle_dedup: format!("internat_recap:{eleve}:{jour}:{user}"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["email", "push"],
                    },
                    source,
                    maintenant,
                )
                .await?;
                n += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
