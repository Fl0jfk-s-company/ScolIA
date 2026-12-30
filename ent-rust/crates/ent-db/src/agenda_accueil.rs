//! Socle 19, lot AG9 : **liste du jour à l'accueil** — rendez-vous où une famille est attendue sur place et événements qui
//! concernent le public. Droit `accueil.visiteurs`. Jamais de motif ; rendez-vous restreint : ni nature ni élève ;
//! événement non public : ni titre (R-AG5, R-AG7).

use chrono::{NaiveDate, NaiveTime};
use ent_auth::Action;
use ent_types::agenda::{AttenduAccueil, JourAccueil, TYPES_INTEGRES};

use crate::agenda::{instants, tz_sql};
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "vie_scolaire" => "Rendez-vous de vie scolaire",
        "direction" => "Rendez-vous avec la direction",
        "orientation" => "Rendez-vous d'orientation",
        "convocation" => "Convocation",
        _ => "Rendez-vous",
    }
}

/// Libellé d'un événement non public : le type seulement, rien s'il est restreint.
fn libelle_confidentiel(confidentialite: &str, type_code: &str) -> String {
    if confidentialite == "restreint" {
        return "Événement confidentiel".to_string();
    }
    TYPES_INTEGRES
        .iter()
        .find(|(c, _, _)| *c == type_code)
        .map_or_else(|| "Événement".to_string(), |(_, l, _)| (*l).to_string())
}

impl PgEnt {
    /// `jour` absent : aujourd'hui au fuseau de l'établissement.
    pub async fn agenda_accueil_jour(
        &self,
        a: &Acteur<'_>,
        jour: Option<NaiveDate>,
    ) -> Result<JourAccueil, EntDbError> {
        self.exiger_action_etab(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::AccueilVisiteurs,
        )
        .await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let jour = match jour {
            Some(j) => j,
            None => sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, now())")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?,
        };
        let (debut, fin, _) = instants(&mut tx, etab, jour, None, jour, None).await?;
        let tz = tz_sql("$1");
        let mut elements: Vec<AttenduAccueil> = Vec::new();

        type Rdv = (
            NaiveTime,
            NaiveTime,
            bool,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let rows: Vec<Rdv> = sqlx::query_as(&format!(
            "SELECT (r.debut AT TIME ZONE {tz})::time, (r.fin AT TIME ZONE {tz})::time, r.restreint, r.nature, r.statut,
                    COALESCE(s.libelle, r.lieu_texte), h.display_name,
                    NULLIF(concat_ws(' ', e.prenom, e.nom), ''),
                    (SELECT string_agg(coalesce(u.display_name, '(sans nom)'), '|' ORDER BY u.display_name)
                       FROM ent_agenda_rdv_participant p JOIN ent_user u ON u.id = p.user_id
                      WHERE p.etablissement_id = r.etablissement_id AND p.rdv_id = r.id AND p.role = 'responsable'
                        AND p.retire_le IS NULL AND NOT p.informe_seulement)
               FROM ent_agenda_rdv r
               JOIN ent_user h ON h.id = r.hote_user_id
               LEFT JOIN ent_salle s ON s.etablissement_id = r.etablissement_id AND s.id = r.salle_id
               LEFT JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.debut >= $2 AND r.debut < $3 AND r.modalite = 'sur_place'
                AND r.statut IN ('confirme', 'honore', 'non_venu', 'annule')
              ORDER BY r.debut LIMIT 500"
        ))
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (hd, hf, restreint, nature, statut, lieu, hote, eleve, attendus) in rows {
            // Sans responsable attendu (élève ou collègue seuls), l'accueil n'a personne à recevoir.
            let Some(attendus) = attendus else { continue };
            let libelle = if restreint {
                "Rendez-vous".to_string()
            } else {
                match eleve {
                    Some(n) => format!("{} — élève : {n}", libelle_nature(&nature)),
                    None => libelle_nature(&nature).to_string(),
                }
            };
            elements.push(AttenduAccueil {
                genre: "rendez_vous".into(),
                heure_debut: Some(hd),
                heure_fin: Some(hf),
                libelle,
                lieu,
                // Un rendez-vous restreint ne nomme pas son hôte : il suffirait à révéler le motif
                // (PsyEN, assistante sociale), conception 19 §AG9.
                hote_nom: hote.filter(|_| !restreint),
                attendus: attendus.split('|').map(str::to_string).collect(),
                nb_familles: 0,
                confidentiel: restreint,
                annule: statut == "annule",
            });
        }

        type Ev = (
            Option<NaiveTime>,
            Option<NaiveTime>,
            String,
            String,
            String,
            String,
            Option<String>,
            Option<String>,
            i64,
        );
        let rows: Vec<Ev> = sqlx::query_as(&format!(
            "SELECT CASE WHEN x.journee_entiere THEN NULL ELSE (x.debut AT TIME ZONE {tz})::time END,
                    CASE WHEN x.journee_entiere THEN NULL ELSE (x.fin AT TIME ZONE {tz})::time END,
                    x.titre, x.confidentialite, x.statut, x.type_code, x.lieu, x.organisateur, x.familles
               FROM (SELECT e.debut, e.fin, e.journee_entiere, e.titre, e.confidentialite, e.statut, e.type_code,
                            COALESCE(s.libelle, e.lieu_texte) AS lieu, u.display_name AS organisateur,
                            (SELECT count(*) FROM ent_agenda_participant p
                              WHERE p.etablissement_id = e.etablissement_id AND p.evenement_id = e.id
                                AND p.role = 'famille') AS familles
                       FROM ent_agenda_evenement e
                       LEFT JOIN ent_salle s ON s.etablissement_id = e.etablissement_id AND s.id = e.salle_id
                       LEFT JOIN ent_user u ON u.id = e.organisateur_user_id
                      WHERE e.etablissement_id = $1 AND e.debut < $3 AND e.fin > $2
                        AND e.statut IN ('publie', 'annule') AND e.type_code <> 'feuille_semaine') x
              WHERE x.confidentialite = 'etablissement' OR x.familles > 0
              ORDER BY x.debut LIMIT 500"
        ))
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (hd, hf, titre, confidentialite, statut, type_code, lieu, organisateur, familles) in
            rows
        {
            let confidentiel = confidentialite != "etablissement";
            elements.push(AttenduAccueil {
                genre: "evenement".into(),
                heure_debut: hd,
                heure_fin: hf,
                libelle: if confidentiel {
                    libelle_confidentiel(&confidentialite, &type_code)
                } else {
                    titre
                },
                lieu,
                hote_nom: organisateur,
                attendus: Vec::new(),
                nb_familles: familles,
                confidentiel,
                annule: statut == "annule",
            });
        }
        tx.commit().await.map_err(db)?;
        elements.sort_by(|x, y| {
            x.heure_debut
                .cmp(&y.heure_debut)
                .then_with(|| x.libelle.cmp(&y.libelle))
        });
        Ok(JourAccueil { jour, elements })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelle_sans_titre_ni_motif() {
        assert_eq!(
            libelle_confidentiel("restreint", "reunion_parents"),
            "Événement confidentiel"
        );
        assert_eq!(
            libelle_confidentiel("participants", "reunion_parents"),
            "Réunion avec les familles"
        );
        assert_eq!(
            libelle_confidentiel("participants", "type_local"),
            "Événement"
        );
        assert_eq!(libelle_nature("psychologue"), "Rendez-vous");
    }
}
