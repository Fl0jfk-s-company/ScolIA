//! Socle 40, RES-120 : un élève dont l'inscription est **validée** et dont le régime comprend des repas est inscrit au
//! service sans geste du secrétariat (qui ajuste ensuite). Seuls les élèves qui n'ont **jamais** eu de jours de repas sont
//! concernés : un retrait fait à la main n'est jamais défait.

use crate::internat_sorties::avis::comptes_avec_action_tx;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::restauration_r1;
use crate::restauration_r1::db;
use crate::restauration_r3::compter;
use crate::restauration_r5_menus::{JourSemaine, LigneMenuSaisie};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Timelike, Utc};
use domain_eleve::{JoursMasque, OptionMenu};
use ent_auth::Action;
use serde::Serialize;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// Écart, entre la prévision de la veille et celle du jour, au-delà duquel la cuisine est prévenue (RES-192).
const ECART_MIN: i32 = 5;
const ECART_POUR_CENT: i32 = 10;

/// Les jours de repas d'un élève pour un service, avec la demande de changement en cours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JoursRepasEleve {
    pub activite_id: Uuid,
    pub service: String,
    /// Lundi à dimanche : jours ouverts du service.
    pub ouverts: [bool; 7],
    pub jours: [bool; 7],
    pub demande: Option<DemandeJoursVue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DemandeJoursVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub activite_id: Uuid,
    pub service: String,
    pub jours: [bool; 7],
    pub a_partir_de: NaiveDate,
    pub statut: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicationMenus {
    pub copies: usize,
    pub ignores: usize,
}

fn masque(j: [bool; 7]) -> JoursMasque {
    JoursMasque {
        lun: j[0],
        mar: j[1],
        mer: j[2],
        jeu: j[3],
        ven: j[4],
        sam: j[5],
        dim: j[6],
    }
}

fn tableau(j: JoursMasque) -> [bool; 7] {
    [j.lun, j.mar, j.mer, j.jeu, j.ven, j.sam, j.dim]
}

fn jours_de(r: &sqlx::postgres::PgRow) -> [bool; 7] {
    ["lun", "mar", "mer", "jeu", "ven", "sam", "dim"].map(|c| r.get::<bool, _>(c))
}

fn demande_de(r: &sqlx::postgres::PgRow) -> DemandeJoursVue {
    DemandeJoursVue {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        nom: r.get("nom"),
        prenom: r.get("prenom"),
        classe: r.get("classe"),
        activite_id: r.get("activite_id"),
        service: r.get("service"),
        jours: jours_de(r),
        a_partir_de: r.get("a_partir_de"),
        statut: r.get("statut"),
    }
}

const DEMANDES: &str =
    "SELECT d.id, d.eleve_id, e.nom, e.prenom, e.classe, d.activite_id, a.libelle AS service,
        d.lun, d.mar, d.mer, d.jeu, d.ven, d.sam, d.dim, d.a_partir_de, d.statut
   FROM ent_repas_demande_jours d
   JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
   JOIN ent_repas_activite a ON a.etablissement_id = d.etablissement_id AND a.id = d.activite_id";

#[allow(clippy::too_many_arguments)]
async fn prevenir_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    eleve: Option<Uuid>,
    source: Uuid,
    nature: &str,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    notifier_personne(
        &mut *conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind: nature,
            titre,
            corps,
            eleve_id: eleve,
            notification_id: None,
            source_type: "evenement",
            source_id: source,
            cle_dedup: format!("{nature}:{source}"),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        source,
        Utc::now(),
    )
    .await?;
    Ok(())
}

impl PgEnt {
    /// Renvoie le nombre d'élèves inscrits au service.
    pub async fn repas_inscrire_valides_a(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab)
            .await
            .map_err(restauration_r1::db)?;
        let candidats: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT d.eleve_id FROM ent_inscription_dossier d
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.etat = 'validee' AND d.eleve_id IS NOT NULL
                AND (e.date_sortie IS NULL OR e.date_sortie >= $2)
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_grille_repas g WHERE g.etablissement_id = d.etablissement_id AND g.eleve_id = d.eleve_id)
              LIMIT 500",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(restauration_r1::db)?;
        tx.commit().await.map_err(restauration_r1::db)?;
        if candidats.is_empty() {
            return Ok(0);
        }
        self.repas_poser_selon_regime(etab, &candidats, jour).await
    }

    /// La tâche, tous établissements (toutes les quinze minutes).
    pub async fn repas_inscriptions_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("repas_inscriptions_validees"),
        )
        .await
        .map_err(restauration_r1::db)?
        {
            let jour = self.aujourdhui_etablissement(etab).await?;
            match self.repas_inscrire_valides_a(etab, jour).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "inscription à la restauration non posée pour un établissement")
                }
            }
        }
        Ok(total)
    }

    /// RES-122 : les jours de repas d'un élève et la demande en attente (famille, élève, restauration).
    pub async fn repas_jours_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<JoursRepasEleve>, EntDbError> {
        self.repas_acces_eleve(etab, acteur, role, eleve, false)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let services = self.repas_services_ouverts(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut v = Vec::with_capacity(services.len());
        for (activite_id, service, ouverts) in services {
            let grille = sqlx::query(
                "SELECT lun, mar, mer, jeu, ven, sam, dim FROM ent_eleve_grille_repas
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3
                    AND date_debut <= $4 AND (date_fin IS NULL OR date_fin >= $4)",
            )
            .bind(etab)
            .bind(eleve)
            .bind(activite_id)
            .bind(jour)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let demande = sqlx::query(&format!(
                "{DEMANDES} WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.activite_id = $3 AND d.statut = 'en_attente'"
            ))
            .bind(etab)
            .bind(eleve)
            .bind(activite_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            v.push(JoursRepasEleve {
                activite_id,
                service,
                ouverts: tableau(ouverts),
                jours: grille.as_ref().map(jours_de).unwrap_or([false; 7]),
                demande: demande.as_ref().map(demande_de),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// RES-122 : la famille (ou l'élève qui gère ses repas) demande de nouveaux jours ; la restauration décide.
    #[allow(clippy::too_many_arguments)]
    pub async fn repas_demander_jours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        activite: Uuid,
        jours: [bool; 7],
        a_partir_de: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.repas_acces_eleve(etab, acteur, role, eleve, true)
            .await?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        if a_partir_de <= aujourdhui || a_partir_de > aujourdhui + Duration::days(400) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "le changement prend effet à partir de demain",
            ));
        }
        let (_, ouverture) = self.repas_service(etab, activite).await?;
        if jours
            .iter()
            .zip(tableau(ouverture))
            .any(|(voulu, ouvert)| *voulu && !ouvert)
        {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "le service n'est pas ouvert ce jour-là",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_repas_demande_jours SET statut = 'remplacee'
              WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3 AND statut = 'en_attente'",
        )
        .bind(etab)
        .bind(eleve)
        .bind(activite)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_repas_demande_jours
                 (id, etablissement_id, eleve_id, activite_id, lun, mar, mer, jeu, ven, sam, dim, a_partir_de, demandee_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(activite)
        .bind(jours[0])
        .bind(jours[1])
        .bind(jours[2])
        .bind(jours[3])
        .bind(jours[4])
        .bind(jours[5])
        .bind(jours[6])
        .bind(a_partir_de)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for u in comptes_avec_action_tx(&mut tx, etab, Action::RepasGerer).await? {
            if u != acteur {
                prevenir_tx(
                    &mut tx,
                    etab,
                    u,
                    None,
                    id,
                    "repas_demande_jours",
                    "Changement de jours de repas demandé",
                    "Une famille demande à changer les jours de repas d'un élève. À accepter ou refuser dans la restauration.",
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les demandes en attente (restauration).
    pub async fn repas_demandes_jours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeJoursVue>, EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(&format!(
            "{DEMANDES} WHERE d.etablissement_id = $1 AND d.statut = 'en_attente' ORDER BY d.demandee_le LIMIT 500"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let v: Vec<DemandeJoursVue> = l.iter().map(demande_de).collect();
        let ids: Vec<Uuid> = v.iter().map(|d| d.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        Ok(v.into_iter()
            .filter(|d| !caches.contains(&d.eleve_id))
            .collect())
    }

    /// Accepte (les jours sont posés à la date demandée) ou refuse une demande, et prévient le demandeur.
    pub async fn repas_demande_jours_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        accepter: bool,
    ) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = sqlx::query(
            "SELECT eleve_id, activite_id, lun, mar, mer, jeu, ven, sam, dim, a_partir_de, statut, demandee_par
               FROM ent_repas_demande_jours WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        tx.commit().await.map_err(db)?;
        let eleve: Uuid = d.get("eleve_id");
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        if d.get::<String, _>("statut") != "en_attente" {
            return Err(EntDbError::Domain(domain_eleve::DomainError::Conflit));
        }
        if accepter {
            let jour = self.aujourdhui_etablissement(etab).await?;
            self.poser_grille_repas(domain_eleve::PoserGrilleRepas {
                etablissement_id: etab,
                eleve_id: eleve,
                activite_id: d.get("activite_id"),
                jours: masque(jours_de(&d)),
                date_debut: d.get::<NaiveDate, _>("a_partir_de").max(jour),
                actor_user_id: Some(acteur.to_string()),
            })
            .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_repas_demande_jours SET statut = $3, decidee_par = $4, decidee_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'en_attente'",
        )
        .bind(etab)
        .bind(id)
        .bind(if accepter { "acceptee" } else { "refusee" })
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(domain_eleve::DomainError::Conflit));
        }
        prevenir_tx(
            &mut tx,
            etab,
            d.get("demandee_par"),
            Some(eleve),
            id,
            "repas_demande_reponse",
            "Jours de repas",
            if accepter {
                "Votre demande de changement des jours de repas est acceptée."
            } else {
                "Votre demande de changement des jours de repas n'est pas acceptée. La restauration peut vous renseigner."
            },
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// RES-181 et RES-192 : fige seule les prévisions J-7, J-1 et J0 des services de repas, et prévient la cuisine
    /// quand le jour s'écarte nettement de la veille. Rend le nombre d'instantanés posés.
    pub async fn repas_previsions_auto_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (aujourdhui, heure): (NaiveDate, chrono::NaiveTime) = sqlx::query_as(
            "SELECT ($2 AT TIME ZONE ent_internat_fuseau($1))::date, ($2 AT TIME ZONE ent_internat_fuseau($1))::time",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let services: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_repas_activite WHERE etablissement_id = $1 AND actif AND kind IN ('midi', 'soir')",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut poses = 0;
        for activite in services {
            let (libelle, ouverture) = self.repas_service(etab, activite).await?;
            for (ecart, instant) in [(7_i64, "j_moins_7"), (1, "j_moins_1"), (0, "j0")] {
                // La veille et le jour même se figent après 10 h, une fois les absences du matin connues.
                if ecart < 7 && heure.hour() < 10 {
                    continue;
                }
                let jour = aujourdhui + Duration::days(ecart);
                if !tableau(ouverture)[jour.weekday().num_days_from_monday() as usize] {
                    continue;
                }
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let deja: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_repas_prevision
                      WHERE etablissement_id = $1 AND activite_id = $2 AND jour = $3 AND instant = $4)",
                )
                .bind(etab)
                .bind(activite)
                .bind(jour)
                .bind(instant)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                tx.commit().await.map_err(db)?;
                if deja {
                    continue;
                }
                let c = compter(
                    &self
                        .repas_eleves_du_jour(etab, activite, jour, ouverture)
                        .await?,
                );
                if c.total == 0 {
                    continue;
                }
                let n = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
                let id = Uuid::new_v4();
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let pose = sqlx::query(
                    "INSERT INTO ent_repas_prevision (id, etablissement_id, activite_id, jour, instant, total, forfait,
                                                      reserves, retires, paniers_famille)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT DO NOTHING",
                )
                .bind(id)
                .bind(etab)
                .bind(activite)
                .bind(jour)
                .bind(instant)
                .bind(n(c.total))
                .bind(n(c.forfait))
                .bind(n(c.reserves))
                .bind(n(c.retires))
                .bind(n(c.paniers_famille))
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
                poses += pose as usize;
                if pose > 0 && instant == "j0" {
                    let veille: Option<i32> = sqlx::query_scalar(
                        "SELECT total FROM ent_repas_prevision
                          WHERE etablissement_id = $1 AND activite_id = $2 AND jour = $3 AND instant = 'j_moins_1'",
                    )
                    .bind(etab)
                    .bind(activite)
                    .bind(jour)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                    if let Some(v) = veille {
                        let d = n(c.total) - v;
                        if d.abs() >= ECART_MIN.max(v * ECART_POUR_CENT / 100) {
                            let corps = format!(
                                "{libelle} : {} repas prévus aujourd'hui contre {v} hier soir ({d:+}).",
                                c.total
                            );
                            for u in
                                comptes_avec_action_tx(&mut tx, etab, Action::RepasGerer).await?
                            {
                                prevenir_tx(
                                    &mut tx,
                                    etab,
                                    u,
                                    None,
                                    id,
                                    "repas_ecart_prevision",
                                    "Effectif du jour modifié",
                                    &corps,
                                )
                                .await?;
                            }
                        }
                    }
                }
                tx.commit().await.map_err(db)?;
            }
        }
        Ok(poses)
    }

    /// La tâche, tous établissements (toutes les quinze minutes).
    pub async fn repas_previsions_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("repas_previsions"),
        )
        .await
        .map_err(db)?
        {
            match self.repas_previsions_auto_a(etab, Utc::now()).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "prévision des repas non figée pour un établissement")
                }
            }
        }
        Ok(total)
    }

    /// RES-204 : recopie en brouillon la semaine `source` sur la semaine `cible`. Les jours déjà composés restent.
    pub async fn menu_semaine_dupliquer_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        activite: Uuid,
        source: NaiveDate,
        cible: NaiveDate,
    ) -> Result<DuplicationMenus, EntDbError> {
        if source == cible || (cible - source).num_days() % 7 != 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "choisissez une autre semaine",
            ));
        }
        let origine: Vec<JourSemaine> = self
            .menus_semaine_for_actor(etab, role, activite, source)
            .await?;
        let pris: std::collections::HashSet<NaiveDate> = self
            .menus_semaine_for_actor(etab, role, activite, cible)
            .await?
            .into_iter()
            .map(|j| j.jour)
            .collect();
        let mut r = DuplicationMenus {
            copies: 0,
            ignores: 0,
        };
        for j in origine {
            let jour = j.jour + (cible - source);
            let lignes = if j.publiees.is_empty() {
                j.brouillon.unwrap_or_default()
            } else {
                j.publiees
            };
            if pris.contains(&jour) || lignes.is_empty() {
                r.ignores += 1;
                continue;
            }
            let saisie: Vec<LigneMenuSaisie> = lignes
                .iter()
                .map(|l| LigneMenuSaisie {
                    plat_id: l.plat_id,
                    option: l.option.as_deref().and_then(OptionMenu::parse),
                })
                .collect();
            match self
                .menu_brouillon_poser_for_actor(etab, role, activite, jour, &saisie)
                .await
            {
                Ok(_) => r.copies += 1,
                // Un plat retiré du catalogue depuis : le jour reste à composer à la main.
                Err(EntDbError::Refus(..)) => r.ignores += 1,
                Err(e) => return Err(e),
            }
        }
        Ok(r)
    }
}
