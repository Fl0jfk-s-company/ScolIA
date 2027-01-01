//! Socle 17, compléments : informations du jour (ANN-199, écran du hall §18), tableau de bord du budget d'attention
//! (ANN-230), « où apparaît l'image de mon enfant » (ANN-188), personnels sans compte (ANN-178), missions et équipes
//! que l'on peut viser (ANN-177), affiche avec QR (§14.2) et retrait d'une annonce reprise (AN1c).

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use ent_auth::Role;
use ent_pdf::{Align, Document, Meta, Police};
use serde::Serialize;
use uuid::Uuid;

use crate::publications::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;

/// AN1c : le retrait d'une publication reprise d'une ancienne annonce retire aussi l'annonce (les familles la lisent
/// à sa place d'origine) et annule ses avis encore en attente.
pub(crate) async fn retirer_annonce_reprise(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
    acteur: Uuid,
    motif: &str,
) -> Result<(), EntDbError> {
    let annonce: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT annonce_id FROM ent_pub_publication WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(publication)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(annonce) = annonce.and_then(|(a,)| a) else {
        return Ok(());
    };
    sqlx::query(
        "UPDATE ent_annonce SET statut = 'retiree', retiree_par = $3, retiree_le = now(), retiree_motif = $4
          WHERE etablissement_id = $1 AND id = $2 AND statut = 'publiee'",
    )
    .bind(etab)
    .bind(annonce)
    .bind(acteur)
    .bind(motif)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE ent_notification_envoi SET statut = 'annule', traite_le = now()
          WHERE etablissement_id = $1 AND source_type = 'systeme' AND source_id = $2 AND statut = 'en_attente'",
    )
    .bind(etab)
    .bind(annonce)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM ent_notification
          WHERE etablissement_id = $1 AND source_event_id = $2 AND kind = 'annonce' AND lu_le IS NULL",
    )
    .bind(etab)
    .bind(annonce)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Ce que l'on peut dire d'une journée sans citer personne.
#[derive(Debug, Clone, Default, Serialize)]
pub struct InformationsDuJour {
    /// Plats des menus publiés du jour.
    pub menus: Vec<String>,
    /// « cours de 4ᵉ2 de 10:00 annulé » : jamais le nom d'un personnel ni un motif.
    pub cours_annules: Vec<String>,
}

pub(crate) async fn menus_du_jour(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<String>, EntDbError> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT p.libelle
           FROM ent_repas_menu m
           JOIN ent_repas_menu_version v ON v.etablissement_id = m.etablissement_id AND v.menu_id = m.id
                                        AND v.etat = 'publie'
           JOIN ent_repas_menu_ligne l ON l.etablissement_id = v.etablissement_id AND l.menu_version_id = v.id
           JOIN ent_repas_plat p ON p.etablissement_id = l.etablissement_id AND p.id = l.plat_id
          WHERE m.etablissement_id = $1 AND m.jour = $2
          GROUP BY p.libelle ORDER BY min(l.rang), p.libelle LIMIT 30",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(l,)| l).collect())
}

/// Cours annulés du jour ; `classes` : les seules classes à montrer (`None` : toutes).
pub(crate) async fn cours_annules_du_jour(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    classes: Option<&[Uuid]>,
) -> Result<Vec<String>, EntDbError> {
    let rows: Vec<(String, NaiveTime, String)> = sqlx::query_as(
        "SELECT DISTINCT classe, heure_debut, matiere_libelle FROM ent_edt_seance
          WHERE etablissement_id = $1 AND jour = $2 AND statut = 'annulee' AND retiree_le IS NULL
            AND ($3::uuid[] IS NULL OR classe_id = ANY($3))
          ORDER BY heure_debut, classe LIMIT 60",
    )
    .bind(etab)
    .bind(jour)
    .bind(classes.map(<[Uuid]>::to_vec))
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(classe, debut, matiere)| {
            format!("{classe} : {matiere} de {} annulé", debut.format("%H:%M"))
        })
        .collect())
}

/// Consigne neutre de l'alerte réelle en cours (jamais un exercice).
pub(crate) async fn alerte_publique(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
) -> Result<Option<String>, EntDbError> {
    let kind: Option<(String,)> = sqlx::query_as(
        "SELECT kind FROM ent_accueil_alerte
          WHERE etablissement_id = $1 AND levee_le IS NULL AND NOT exercice
            AND declenchee_le > now() - interval '12 hours'
          ORDER BY declenchee_le DESC LIMIT 1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(kind.map(|(k,)| {
        match k.as_str() {
            "incendie" | "evacuation" => "Alerte : évacuation. Suivez les consignes du personnel.",
            _ => "Alerte en cours. Suivez les consignes du personnel.",
        }
        .to_string()
    }))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AuteurBudget {
    pub auteur: Option<String>,
    pub nb_publications: i64,
    /// Avis (une personne, une publication) envoyés sur 30 jours.
    pub nb_avis: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct NiveauBudget {
    pub niveau: String,
    pub nb_familles: i64,
    pub avis_moyens_7j: f64,
    pub nb_au_dela: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableauBudget {
    pub seuil: i64,
    pub auteurs: Vec<AuteurBudget>,
    pub niveaux: Vec<NiveauBudget>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Apparition {
    pub publication_id: Uuid,
    pub image_id: Uuid,
    pub titre: String,
    pub publiee_le: DateTime<Utc>,
    pub eleve_id: Uuid,
    pub prenom: Option<String>,
    pub texte_alternatif: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CiblePersonnels {
    /// `mission` | `equipe`.
    pub type_: &'static str,
    pub id: Uuid,
    pub libelle: String,
}

impl PgEnt {
    /// Informations du jour pour un enfant (responsable) ou pour soi (élève).
    pub async fn pub_informations_du_jour_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<InformationsDuJour, EntDbError> {
        let eleve = match Role::parse(role) {
            Some(Role::Parent) => {
                let id = eleve.ok_or(EntDbError::SaisieInvalide("préciser l'enfant"))?;
                let enfants = self.mes_enfants_for_parent(etab, user, role).await?;
                if !enfants.iter().any(|e| e.eleve.id == id) {
                    return Err(introuvable());
                }
                id
            }
            Some(Role::Eleve) => self
                .eleve_id_for_compte(etab, user)
                .await?
                .ok_or_else(introuvable)?,
            _ => return Err(EntDbError::Forbidden),
        };
        let classes = self.classes_de_eleve(etab, eleve).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        Ok(InformationsDuJour {
            menus: menus_du_jour(&mut tx, etab, jour).await?,
            cours_annules: cours_annules_du_jour(&mut tx, etab, jour, Some(&classes)).await?,
        })
    }

    async fn exiger_publieur_etablissement(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self.limite_publieur(etab, user, role).await?.is_some() {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// Qui consomme l'attention des familles (agrégats seulement, direction).
    pub async fn pub_tableau_budget_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<TableauBudget, EntDbError> {
        self.exiger_publieur_etablissement(etab, user, role).await?;
        if !matches!(Role::parse(role), Some(Role::Direction | Role::Admin)) {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let seuil = structure::entier(&mut tx, etab, "publications.budget_attention").await?;
        let auteurs: Vec<AuteurBudget> = sqlx::query_as(
            "SELECT COALESCE(NULLIF(btrim(concat_ws(' ', pp.prenom, pp.nom)), ''), NULLIF(btrim(u.display_name), '')) AS auteur,
                    count(DISTINCT p.id) AS nb_publications,
                    count(DISTINCT (e.source_id, e.destinataire_user_id))
                        FILTER (WHERE e.source_id IS NOT NULL) AS nb_avis
               FROM ent_pub_publication p
               LEFT JOIN ent_profil_personnel pp ON pp.user_id = p.auteur_user_id
               LEFT JOIN ent_user u ON u.id = p.auteur_user_id
               LEFT JOIN ent_notification_envoi e ON e.etablissement_id = p.etablissement_id
                    AND e.source_type = 'systeme' AND e.source_id = p.id AND e.statut <> 'annule'
              WHERE p.etablissement_id = $1 AND p.publiee_le > now() - interval '30 days'
              GROUP BY p.auteur_user_id, pp.prenom, pp.nom, u.display_name
              ORDER BY nb_avis DESC, nb_publications DESC LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let niveaux: Vec<NiveauBudget> = sqlx::query_as(
            "WITH avis AS (
                 SELECT destinataire_user_id AS u, count(DISTINCT source_id) AS n FROM ent_notification_envoi
                  WHERE etablissement_id = $1 AND source_type = 'systeme' AND cle_dedup LIKE 'pub:%'
                    AND statut <> 'annule' AND created_at > now() - interval '7 days'
                  GROUP BY destinataire_user_id),
             familles AS (
                 SELECT DISTINCT l.user_id AS u, c.niveau_id
                   FROM ent_eleve_lien_annonces_sollicitable l
                   JOIN ent_affectation a ON a.etablissement_id = l.etablissement_id AND a.eleve_id = l.eleve_id
                        AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2)
                   JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                  WHERE l.etablissement_id = $1 AND l.user_id IS NOT NULL)
             SELECT n.libelle AS niveau, count(*) AS nb_familles,
                    avg(COALESCE(avis.n, 0))::float8 AS avis_moyens_7j,
                    count(*) FILTER (WHERE $3 > 0 AND COALESCE(avis.n, 0) >= $3) AS nb_au_dela
               FROM familles f
               JOIN ent_niveau n ON n.etablissement_id = $1 AND n.id = f.niveau_id
               LEFT JOIN avis ON avis.u = f.u
              GROUP BY n.libelle, n.ordre ORDER BY n.ordre, n.libelle",
        )
        .bind(etab)
        .bind(jour)
        .bind(seuil)
        .fetch_all(&mut *tx)
        .await?;
        Ok(TableauBudget {
            seuil,
            auteurs,
            niveaux,
        })
    }

    /// Images où un élève de la personne (responsable titulaire, ou élève majeur) est déclaré reconnaissable.
    pub async fn pub_apparitions_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<Apparition>, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let eleves: Vec<Uuid> = match Role::parse(role) {
            Some(Role::Parent) => {
                let r: Vec<(Uuid,)> = sqlx::query_as(
                    "SELECT DISTINCT eleve_id FROM ent_eleve_lien_annonces
                      WHERE etablissement_id = $1 AND user_id = $2 AND autorite_parentale",
                )
                .bind(etab)
                .bind(user)
                .fetch_all(&mut *tx)
                .await?;
                r.into_iter().map(|(e,)| e).collect()
            }
            Some(Role::Eleve) => {
                let r: Vec<(Uuid,)> = sqlx::query_as(
                    "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
                )
                .bind(etab)
                .bind(user)
                .fetch_all(&mut *tx)
                .await?;
                let ids: Vec<Uuid> = r.into_iter().map(|(e,)| e).collect();
                crate::documents_coffre::majeurs_parmi(&mut tx, etab, &ids, jour)
                    .await?
                    .into_iter()
                    .collect()
            }
            _ => return Err(EntDbError::Forbidden),
        };
        if eleves.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_as(
            "SELECT i.publication_id, i.id AS image_id, v.titre, p.publiee_le, ie.eleve_id, e.prenom,
                    i.texte_alternatif
               FROM ent_pub_image_eleve ie
               JOIN ent_pub_image i ON i.etablissement_id = ie.etablissement_id AND i.id = ie.image_id
                                   AND i.supprimee_le IS NULL AND i.masquee_le IS NULL
               JOIN ent_pub_publication p ON p.etablissement_id = i.etablissement_id AND p.id = i.publication_id
                                   AND p.statut = 'publiee' AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                   AND v.numero = p.version_courante
               JOIN ent_eleve e ON e.etablissement_id = ie.etablissement_id AND e.id = ie.eleve_id
              WHERE ie.etablissement_id = $1 AND ie.eleve_id = ANY($2)
              ORDER BY p.publiee_le DESC, i.id LIMIT 200",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_all(&mut *tx)
        .await?)
    }

    /// Personnels en poste sans compte : aucune publication ne les atteint (à prévenir autrement).
    pub async fn pub_personnels_sans_compte_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<String>, EntDbError> {
        self.exiger_publieur_etablissement(etab, user, role).await?;
        if !matches!(Role::parse(role), Some(Role::Direction | Role::Admin)) {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT btrim(concat_ws(' ', p.prenom, p.nom))
               FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL AND p.user_id IS NULL
                AND EXISTS (SELECT 1 FROM ent_agent_engagement g WHERE g.etablissement_id = a.etablissement_id
                             AND g.agent_id = a.id AND g.du <= $2 AND (g.au IS NULL OR g.au >= $2))
              ORDER BY p.nom, p.prenom LIMIT 300",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        Ok(rows.into_iter().map(|(n,)| n).collect())
    }

    /// Missions et équipes (non confidentielles) qu'une publication aux personnels peut viser.
    pub async fn pub_cibles_personnels_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<CiblePersonnels>, EntDbError> {
        self.exiger_publieur_etablissement(etab, user, role).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let missions: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT t.id, t.libelle FROM ent_mission m JOIN ent_mission_type t ON t.id = m.type_id
              WHERE m.etablissement_id = $1 AND m.annule_le IS NULL AND m.du <= $2 AND (m.au IS NULL OR m.au >= $2)
              ORDER BY t.libelle",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        let equipes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_equipe
              WHERE etablissement_id = $1 AND NOT confidentielle AND clos_le IS NULL AND du <= $2
                AND (au IS NULL OR au >= $2)
              ORDER BY libelle",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        Ok(missions
            .into_iter()
            .map(|(id, libelle)| CiblePersonnels {
                type_: "mission",
                id,
                libelle,
            })
            .chain(equipes.into_iter().map(|(id, libelle)| CiblePersonnels {
                type_: "equipe",
                id,
                libelle,
            }))
            .collect())
    }

    /// Affiche A4 (même proportion que l'A3) d'une publication **publiée** et non personnelle, avec un QR vers l'ENT
    /// (la lecture exige d'être connecté : rien n'est publié à l'extérieur).
    pub async fn pub_affiche_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.limite_publieur(etab, user, role).await?;
        let (p, _) = self.pub_visible(etab, user, role, publication).await?;
        if p.statut != "publiee" || p.public_vise == "personnels" {
            return Err(EntDbError::ConflitDossier(
                "seule une publication publiée aux familles ou aux élèves s'affiche",
            ));
        }
        if p.nature == "representants" {
            return Err(EntDbError::ConflitDossier(
                "une publication de représentants ne s'affiche pas ici",
            ));
        }
        let mut doc = Document::new(Meta {
            titre: p.titre.clone(),
            auteur: "Établissement".to_string(),
            creation: None,
        });
        doc.espace(40.0);
        doc.texte(&p.titre, Police::HelveticaGras, 40.0, Align::Centre);
        doc.espace(30.0);
        let texte = p
            .chapeau
            .clone()
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| p.corps.clone());
        let mut court: String = texte.chars().take(600).collect();
        if texte.chars().count() > 600 {
            court.push('…');
        }
        doc.texte(&court, Police::Helvetica, 20.0, Align::Centre);
        doc.espace(30.0);
        let lien = format!(
            "{}/web/informations",
            crate::inscriptions_reactions::base_publique().trim_end_matches('/')
        );
        doc.qr(&lien, 170.0, Align::Centre).map_err(|_| {
            EntDbError::SaisieInvalide("adresse du site trop longue pour le code à flasher")
        })?;
        doc.texte(
            "Détails dans l'ENT (connexion nécessaire).",
            Police::Helvetica,
            12.0,
            Align::Centre,
        );
        Ok(doc.octets())
    }
}
