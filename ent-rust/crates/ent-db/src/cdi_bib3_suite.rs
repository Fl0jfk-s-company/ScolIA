//! Socle 45 (CDI), suite de BIB3 : la famille demande les titres au documentaliste (CDI-165), bilan des prêts au départ d'un
//! élève (CDI-242, sans blocage : R-CDI7), tuiles d'accueil « prêts à rendre » (CDI-259) et documentaliste (CDI-260).
//! Aucun titre ne sort vers la famille ni vers la tuile du personnel (R-CDI1, R-CDI3).

use chrono::{NaiveDate, Utc};
use ent_auth::Action;
use ent_types::cdi::DepartPretDto;
use ent_types::portail::{LignePortail, TonLigne, TuilePortail};
use sqlx::Row;
use uuid::Uuid;

use crate::cdi_reservation::exiger_module_actif;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::portail::{action, pluriel, tuile_compteur, Source};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

impl PgEnt {
    /// CDI-165 : un responsable demande les titres en prêt ; le documentaliste en juge et répond par la messagerie.
    /// Une demande par jour et par élève suffit (les suivantes ne renvoient pas d'avis).
    pub async fn cdi_titres_demander_for_user(&self, etab: Uuid, user: Uuid, eleve: Uuid) -> Result<(), EntDbError> {
        if self.lien_parent_eleve(etab, user, eleve).await?.is_none() {
            return Err(introuvable());
        }
        let jour = domain_eleve::horloge::jour_paris();
        // Le nom d'un élève protégé ne part pas par courriel ni sur un écran verrouillé.
        let protege = !self.eleves_proteges_parmi(etab, &[eleve]).await?.is_empty();
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut t, etab).await?;
        let eleve_nom: Option<String> = sqlx::query_scalar(
            "SELECT e.prenom || ' ' || e.nom FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.id = $2 AND EXISTS (
                    SELECT 1 FROM ent_pret p JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.emprunteur_personne_id
                     WHERE p.etablissement_id = $1 AND pe.eleve_id = e.id AND p.etat = 'ouvert')",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let Some(nom) = eleve_nom else {
            return Err(refus(RefusMetier::Conflit, "Aucun document du CDI n'est en prêt."));
        };
        let destinataires = crate::paiements_creancier::comptes_avec_action(self, &mut t, etab, Action::CdiPreter).await?;
        if destinataires.is_empty() {
            return Err(refus(RefusMetier::Conflit, "Personne ne tient le CDI pour le moment : contactez l'établissement."));
        }
        let qui = if protege { "d'un élève au dossier protégé (voyez la direction)".to_string() } else { format!("de {nom}") };
        let corps = format!("La famille {qui} demande les titres des documents en prêt. Répondez par la messagerie si vous le jugez bon.");
        for user_id in destinataires {
            notifier_personne(
                &mut t,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id,
                    kind: "cdi_titres_demande",
                    titre: "CDI : une famille demande des titres",
                    corps: &corps,
                    eleve_id: Some(eleve),
                    notification_id: None,
                    source_type: "systeme",
                    source_id: eleve,
                    cle_dedup: format!("cdi-titres:{eleve}:{jour}:{user_id}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                eleve,
                Utc::now(),
            )
            .await?;
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// CDI-242 : élèves partis ou sur le départ qui ont encore des documents. Rien n'est bloqué.
    pub async fn cdi_departs_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<DepartPretDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter).await?;
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Un départ annoncé compte dès qu'il est plus proche que le délai réglé (30 jours par défaut).
        let avance = crate::structure_etab::structure::entier(&mut t, etab, "cdi.rappel_depart_jours").await?;
        let limite: NaiveDate = domain_eleve::horloge::jour_paris() + chrono::Duration::days(avance);
        let lignes = sqlx::query(
            "SELECT e.id, e.nom, e.prenom, e.classe, e.date_sortie, count(*) AS en_cours
               FROM ent_pret p
               JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.emprunteur_personne_id
               JOIN ent_eleve e ON e.etablissement_id = pe.etablissement_id AND e.id = pe.eleve_id
              WHERE p.etablissement_id = $1 AND p.etat = 'ouvert' AND e.date_sortie IS NOT NULL AND e.date_sortie <= $2
              GROUP BY e.id, e.nom, e.prenom, e.classe, e.date_sortie
              ORDER BY e.date_sortie, e.nom, e.prenom",
        )
        .bind(etab)
        .bind(limite)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(lignes
            .iter()
            .map(|r| DepartPretDto {
                eleve_id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                classe: r.get("classe"),
                date_sortie: r.get("date_sortie"),
                en_cours: r.get("en_cours"),
            })
            .collect())
    }

    /// CDI-259 : « prêts à rendre » sur l'accueil de l'élève ; absente s'il n'a rien à rendre ou si le CDI est fermé.
    pub(crate) async fn tuile_cdi_mes_prets(&self, e: Uuid, u: Uuid) -> Source {
        let mes = match self.cdi_mes_prets_for_user(e, u).await {
            Ok(m) => m,
            Err(EntDbError::Refus(..)) => return Ok(None),
            Err(x) => return Err(x),
        };
        let n = mes.prets.len() as i64;
        if n == 0 {
            return Ok(None);
        }
        let lien = "/web/cdi/mes-prets";
        let mut t = tuile_compteur("cdi.mes_prets", "Prêts à rendre", 4, n, ("document à rendre", "documents à rendre"), "", action("Voir mes prêts", lien));
        t.lignes = mes
            .prets
            .iter()
            .take(3)
            .map(|p| LignePortail {
                libelle: p.titre.clone().unwrap_or_else(|| p.code_barres.clone()),
                detail: Some(format!("À rendre le {}", p.echeance.format("%d/%m/%Y"))),
                ton: if p.en_retard { TonLigne::Attention } else { TonLigne::Neutre },
                lien: Some(lien.into()),
            })
            .collect();
        Ok(Some(t))
    }

    /// CDI-260 : ce qui attend le documentaliste, en nombres seulement.
    pub(crate) async fn tuile_cdi_documentaliste(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        if !self.a_action_etablissement(e, u, r, Action::CdiPreter).await? {
            return Ok(None);
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        if exiger_module_actif(&mut t, e).await.is_err() {
            return Ok(None);
        }
        let avance = crate::structure_etab::structure::entier(&mut t, e, "cdi.rappel_depart_jours").await?;
        let limite = jour + chrono::Duration::days(avance);
        let (retards, reservations, departs): (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_pret WHERE etablissement_id = $1 AND etat = 'ouvert' AND echeance < $2),
                    (SELECT count(*) FROM ent_reservation WHERE etablissement_id = $1 AND etat = 'disponible'),
                    (SELECT count(DISTINCT x.id) FROM ent_pret p
                       JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.emprunteur_personne_id
                       JOIN ent_eleve x ON x.etablissement_id = pe.etablissement_id AND x.id = pe.eleve_id
                      WHERE p.etablissement_id = $1 AND p.etat = 'ouvert' AND x.date_sortie IS NOT NULL AND x.date_sortie <= $3)",
        )
        .bind(e)
        .bind(jour)
        .bind(limite)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let lien = "/web/cdi";
        let lignes: Vec<LignePortail> = [
            (retards, "prêt en retard", "prêts en retard", TonLigne::Attention),
            (reservations, "réservation mise de côté", "réservations mises de côté", TonLigne::Neutre),
            (departs, "départ avec des documents à rendre", "départs avec des documents à rendre", TonLigne::Attention),
        ]
        .into_iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, un, des, ton)| LignePortail { libelle: pluriel(n, un, des), detail: None, ton, lien: Some(lien.into()) })
        .collect();
        let n = retards + reservations + departs;
        let mut tuile: TuilePortail = tuile_compteur(
            "cdi.documentaliste",
            "CDI",
            4,
            n,
            ("point à traiter", "points à traiter"),
            "Rien en attente au CDI",
            action("Ouvrir le CDI", lien),
        );
        tuile.lignes = lignes;
        Ok(Some(tuile))
    }
}
