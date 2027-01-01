//! Socle 46, DEM7 et DEM8 : alertes de l'assemblée des délégués et du conseil de la vie lycéenne, engagements à proposer au
//! livret, calendrier électoral à l'agenda et avis de fin de mandat.

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use uuid::Uuid;

use ent_types::agenda::NouvelEvenement;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, PartialEq, serde::Serialize, sqlx::FromRow)]
pub struct EngagementPropose {
    pub eleve_id: Uuid,
    pub nom: String,
    pub libelle: String,
}

impl PgEnt {
    /// R421-42 (assemblée des délégués : deux réunions par an, la première avant la fin de la 7e semaine) et R421-44 (conseil
    /// de la vie lycéenne réuni avant chaque conseil d'administration ordinaire).
    pub async fn instances_alertes_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<String>, EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::InstancesLire).await? {
            return Err(EntDbError::Forbidden);
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee: Option<(Uuid, NaiveDate)> =
            sqlx::query_as("SELECT id, date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin LIMIT 1")
                .bind(etab)
                .bind(jour)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let Some((annee, rentree)) = annee else { return Ok(Vec::new()) };
        let mut alertes = Vec::new();
        let ag: Option<(i64, i64)> = sqlx::query_as(
            "SELECT count(s.id) FILTER (WHERE s.etat = 'close' AND s.date_seance <= $3), count(s.id) FILTER (WHERE s.etat <> 'annulee') \
               FROM ent_instance i JOIN ref_instance_type rt ON rt.id = i.type_id AND rt.code = 'ag_delegues' \
               LEFT JOIN ent_seance s ON s.etablissement_id = i.etablissement_id AND s.instance_id = i.id \
              WHERE i.etablissement_id = $1 AND i.annee_id = $2 GROUP BY i.id LIMIT 1",
        )
        .bind(etab)
        .bind(annee)
        .bind(rentree + Duration::weeks(7))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((tenue_a_temps, prevues)) = ag {
            if tenue_a_temps == 0 && jour > rentree + Duration::weeks(5) && prevues == 0 {
                alertes.push(format!(
                    "Assemblée des délégués : aucune séance prévue alors qu'une réunion doit avoir lieu avant le {} (fin de la 7e semaine).",
                    (rentree + Duration::weeks(7)).format("%d/%m/%Y")
                ));
            } else if prevues < 2 && jour > rentree + Duration::weeks(24) {
                alertes.push("Assemblée des délégués : moins de deux réunions prévues cette année.".to_string());
            }
        }
        let cvl_manquant: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT ca.date_seance FROM ent_seance ca \
               JOIN ent_instance i ON i.etablissement_id = ca.etablissement_id AND i.id = ca.instance_id \
               JOIN ref_instance_type rt ON rt.id = i.type_id AND rt.code = 'ca' \
              WHERE ca.etablissement_id = $1 AND i.annee_id = $2 AND ca.etat IN ('preparation', 'convoquee') AND ca.date_seance >= $3 \
                AND EXISTS (SELECT 1 FROM ent_instance c JOIN ref_instance_type t ON t.id = c.type_id AND t.code = 'cvl' \
                             WHERE c.etablissement_id = $1 AND c.annee_id = $2) \
                AND NOT EXISTS (SELECT 1 FROM ent_seance v JOIN ent_instance c ON c.etablissement_id = v.etablissement_id AND c.id = v.instance_id \
                                  JOIN ref_instance_type t ON t.id = c.type_id AND t.code = 'cvl' \
                                 WHERE v.etablissement_id = $1 AND c.annee_id = $2 AND v.etat <> 'annulee' AND v.date_seance <= ca.date_seance \
                                   AND v.date_seance > COALESCE((SELECT max(p.date_seance) FROM ent_seance p WHERE p.etablissement_id = $1 \
                                         AND p.instance_id = ca.instance_id AND p.date_seance < ca.date_seance AND p.etat <> 'annulee'), $4)) \
              ORDER BY ca.date_seance LIMIT 1",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .bind(rentree - Duration::days(1))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(d) = cvl_manquant {
            alertes.push(format!("Conseil de la vie lycéenne : à réunir avant le conseil d'administration du {}.", d.format("%d/%m/%Y")));
        }
        Ok(alertes)
    }

    /// IVD-227 : mandats et rôles d'élèves de l'année qui ne figurent pas encore au livret. La saisie reste un geste du CPE.
    pub async fn engagements_a_proposer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<EngagementPropose>, EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::LslEngagements).await? {
            return Err(EntDbError::Forbidden);
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "WITH annee AS (SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin LIMIT 1), \
             roles AS ( \
               SELECT p.eleve_id, i.libelle AS libelle FROM ent_mandat m \
                 JOIN ent_instance_siege sg ON sg.etablissement_id = m.etablissement_id AND sg.id = m.siege_id \
                 JOIN ent_instance i ON i.etablissement_id = sg.etablissement_id AND i.id = sg.instance_id \
                 JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id \
                WHERE m.etablissement_id = $1 AND p.eleve_id IS NOT NULL AND i.annee_id = (SELECT id FROM annee) \
                  AND m.du <= $2 AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR $2 < COALESCE(m.clos_le, m.au_prevu)) \
               UNION \
               SELECT r.eleve_id, CASE r.nature WHEN 'eco_delegue' THEN 'Éco-délégué' WHEN 'delegue_internat' THEN 'Délégué d''internat' ELSE 'Ambassadeur' END \
                 FROM ent_referent_eleve r WHERE r.etablissement_id = $1 AND r.annee_id = (SELECT id FROM annee) AND r.retire_le IS NULL) \
             SELECT x.eleve_id, btrim(e.nom || ' ' || COALESCE(e.prenom, '')) AS nom, x.libelle FROM roles x \
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = x.eleve_id \
              WHERE NOT EXISTS (SELECT 1 FROM lsl_engagement l WHERE l.etablissement_id = $1 AND l.eleve_id = x.eleve_id \
                                  AND l.annee_id = (SELECT id FROM annee) AND l.retire_le IS NULL AND l.libelle = x.libelle) \
              ORDER BY nom, x.libelle LIMIT 500",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// IVD-218 : inscrit les trois dates d'une élection (liste, candidatures, scrutin) à l'agenda, en brouillon : la
    /// publication aux familles et aux personnels reste une décision confirmée depuis l'agenda.
    pub async fn election_agenda_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<u32, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser).await?;
        let e = self.election_detail_for_actor(etab, acteur, role, id).await?.election;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let pris = sqlx::query("INSERT INTO ent_election_agenda (etablissement_id, election_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if pris == 0 {
            return Err(refus("ces dates sont déjà à l'agenda"));
        }
        let mut n = 0;
        for (jour, quoi) in [(e.liste_le, "Liste électorale"), (e.candidatures_le, "Fin des candidatures"), (e.date_scrutin, "Scrutin")] {
            self.agenda_creer_evenement(
                etab,
                acteur,
                role,
                NouvelEvenement {
                    type_code: "reunion".into(),
                    titre: format!("{quoi} : {}", e.libelle),
                    description: None,
                    jour,
                    jour_fin: None,
                    heure_debut: None,
                    heure_fin: None,
                    salle_id: None,
                    lieu_texte: None,
                    confidentialite: Some("etablissement".into()),
                    invites: Vec::new(),
                    coupon: None,
                },
            )
            .await?;
            n += 1;
        }
        Ok(n)
    }

    /// Avis à la personne élue et aux organisateurs quand un mandat à terme fixe finit dans trente jours.
    pub async fn mandats_avis_fin_systeme(&self, etab: Uuid, jour: NaiveDate) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fins: Vec<(Uuid, Option<Uuid>, NaiveDate, String)> = sqlx::query_as(
            "SELECT m.id, p.user_id, m.au_prevu, i.libelle FROM ent_mandat m \
               JOIN ent_instance_siege sg ON sg.etablissement_id = m.etablissement_id AND sg.id = m.siege_id \
               JOIN ent_instance i ON i.etablissement_id = sg.etablissement_id AND i.id = sg.instance_id \
               JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id \
              WHERE m.etablissement_id = $1 AND m.clos_le IS NULL AND m.au_prevu > $2 AND m.au_prevu <= $2 + 30",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if fins.is_empty() {
            return Ok(());
        }
        let organisateurs = crate::acces_controle::comptes_avec_action(self, &mut tx, etab, jour, Action::ElectionsOrganiser).await?;
        for (mandat, user, fin, instance) in fins {
            let mut comptes = organisateurs.clone();
            comptes.extend(user);
            comptes.sort_unstable();
            comptes.dedup();
            let corps = format!("Un mandat ({instance}) prend fin le {}.", fin.format("%d/%m/%Y"));
            crate::notif_modules::notifier_comptes(
                &mut tx,
                &crate::notif_modules::Avis {
                    etablissement_id: etab,
                    kind: "instances.mandat",
                    titre: "Fin de mandat proche",
                    corps: &corps,
                    eleve_id: None,
                    objet_id: mandat,
                    cle: format!("instances.mandat:{mandat}"),
                },
                &comptes,
            )
            .await?;
        }
        tx.commit().await.map_err(db)
    }
}

impl PgEnt {
    /// IVD-261 : ce que les élections et les instances gardent sur la personne qui demande, et rien d'autre.
    pub async fn mes_donnees_electorales(&self, etab: Uuid, acteur: Uuid) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<String> = sqlx::query_scalar(
            "WITH moi AS (SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2) \
             SELECT ligne FROM ( \
               SELECT 1 AS n, m.du AS d, format('Mandat : %s, du %s au %s', i.libelle, to_char(m.du, 'DD/MM/YYYY'), \
                        COALESCE(to_char(COALESCE(m.clos_le, m.au_prevu), 'DD/MM/YYYY'), 'non fixé')) AS ligne \
                 FROM ent_mandat m \
                 JOIN ent_instance_siege sg ON sg.etablissement_id = m.etablissement_id AND sg.id = m.siege_id \
                 JOIN ent_instance i ON i.etablissement_id = sg.etablissement_id AND i.id = sg.instance_id \
                WHERE m.etablissement_id = $1 AND m.personne_id IN (SELECT id FROM moi) \
               UNION ALL \
               SELECT 2, e.date_scrutin, format('Liste électorale : %s (scrutin du %s)%s', e.libelle, to_char(e.date_scrutin, 'DD/MM/YYYY'), \
                        CASE WHEN EXISTS (SELECT 1 FROM ent_election_emargement g WHERE g.etablissement_id = el.etablissement_id \
                              AND g.election_id = el.election_id AND g.electeur_id = el.id) THEN ', a émargé' ELSE '' END) \
                 FROM ent_election_electeur el JOIN ent_election e ON e.etablissement_id = el.etablissement_id AND e.id = el.election_id \
                WHERE el.etablissement_id = $1 AND el.personne_id IN (SELECT id FROM moi) AND el.retire_le IS NULL \
               UNION ALL \
               SELECT 3, e.date_scrutin, format('Candidature : liste %s, %s, rang %s', l.libelle, e.libelle, c.rang) \
                 FROM ent_election_candidat c \
                 JOIN ent_election_liste l ON l.etablissement_id = c.etablissement_id AND l.id = c.liste_id \
                 JOIN ent_election e ON e.etablissement_id = c.etablissement_id AND e.id = c.election_id \
                WHERE c.etablissement_id = $1 AND c.personne_id IN (SELECT id FROM moi) \
               UNION ALL \
               SELECT 4, s.date_scrutin, format('Candidature de délégué : scrutin du %s', to_char(s.date_scrutin, 'DD/MM/YYYY')) \
                 FROM ent_scrutin_candidat c JOIN ent_scrutin s ON s.etablissement_id = c.etablissement_id AND s.id = c.scrutin_id \
                WHERE c.etablissement_id = $1 AND c.personne_id IN (SELECT id FROM moi) AND c.retire_le IS NULL \
             ) x ORDER BY n, d",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(format!(
            "MES DONNÉES : ÉLECTIONS ET INSTANCES\n\n{}\n",
            if lignes.is_empty() { "Aucune donnée.".to_string() } else { lignes.join("\n") }
        ))
    }
}
