//! Socle 45 (CDI), lots BIB10 (portail : sélections, avis d'élèves modérés, listes personnelles, suggestions d'achat) et
//! BIB13 (accès à ses propres données) — `45_CDI.md` §14, §16, §19.
//!
//! * **Avis** (R-CDI15) : rien n'est lu par un tiers avant modération ; la modération porte sur le texte lu (un texte
//!   modifié entre-temps repart en attente). La signature ne rend jamais de compte : « prénom, classe » ou « Un élève »
//!   (toujours pour un élève à la confidentialité renforcée).
//! * Le portail est ouvert au personnel qui consulte le CDI et aux comptes élèves ; les familles n'y entrent pas.
//! * **Listes** : visibles de leur seul propriétaire. **Mes données** : toujours celles du compte de la session, même
//!   module fermé (droit d'accès).

use domain_eleve::{isbn13_depuis, normaliser_texte};
use ent_auth::Action;
use ent_types::cdi_portail::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi_reservation::exiger_module_actif;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const LISTES_MAX: i64 = 20;
const DOCUMENTS_LISTE_MAX: i64 = 200;

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

fn invalide(m: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, m)
}

/// Qui parle : le personnel du CDI, le modérateur (documentaliste) ou un élève.
pub(crate) struct Lecteur {
    pub(crate) moderateur: bool,
    pub(crate) personnel: bool,
    pub(crate) eleve: Option<Uuid>,
}

pub(crate) async fn reglages_tx(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglagesPortailDto, EntDbError> {
    let r = sqlx::query(
        "SELECT avis_actifs, avis_anonymes, suggestions_eleves, selections_personnels, inscriptions_projets_personnels
           FROM ent_cdi_portail_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(match r {
        Some(r) => ReglagesPortailDto {
            avis_actifs: r.get(0),
            avis_anonymes: r.get(1),
            suggestions_eleves: r.get(2),
            selections_personnels: r.get(3),
            inscriptions_projets_personnels: r.get(4),
        },
        None => ReglagesPortailDto {
            avis_actifs: true,
            avis_anonymes: true,
            suggestions_eleves: true,
            selections_personnels: true,
            inscriptions_projets_personnels: true,
        },
    })
}

/// Nom d'un auteur (alias `x`, colonne `auteur_user_id`), pour les seuls modérateurs.
const NOM_AUTEUR: &str = "COALESCE(
    (SELECT trim(concat_ws(' ', e.prenom, e.nom)) FROM ent_eleve_compte k JOIN ent_eleve e ON e.etablissement_id = k.etablissement_id AND e.id = k.eleve_id
      WHERE k.etablissement_id = x.etablissement_id AND k.user_id = x.auteur_user_id),
    (SELECT trim(concat_ws(' ', p.prenom, p.nom)) FROM ent_personne p
      WHERE p.etablissement_id = x.etablissement_id AND p.user_id = x.auteur_user_id AND p.fusionnee_dans IS NULL LIMIT 1),
    'Compte sans fiche')";

async fn avis_tx(
    c: &mut PgConnection,
    etab: Uuid,
    auteur: Option<Uuid>,
    moderation: bool,
) -> Result<Vec<AvisDto>, EntDbError> {
    let l = sqlx::query(&format!(
        "SELECT x.id, x.notice_id, n.titre, x.texte, x.coup_de_coeur, x.anonyme, x.statut, x.motif_refus,
                CASE WHEN $3 THEN {NOM_AUTEUR} END
           FROM ent_cdi_avis x JOIN ent_cdi_notice n ON n.etablissement_id = x.etablissement_id AND n.id = x.notice_id
          WHERE x.etablissement_id = $1 AND ($2::uuid IS NULL OR x.auteur_user_id = $2) AND (NOT $3 OR x.statut = 'en_attente')
          ORDER BY x.modifie_le, x.id LIMIT 500"
    ))
    .bind(etab)
    .bind(auteur)
    .bind(moderation)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| AvisDto {
            id: r.get(0),
            notice_id: r.get(1),
            titre: r.get(2),
            texte: r.get(3),
            coup_de_coeur: r.get(4),
            anonyme: r.get(5),
            statut: r.get(6),
            motif_refus: r.get(7),
            auteur: r.get(8),
        })
        .collect())
}

async fn listes_tx(
    c: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<ListeDto>, EntDbError> {
    let listes = sqlx::query("SELECT id, titre FROM ent_cdi_liste WHERE etablissement_id = $1 AND proprietaire_user_id = $2 ORDER BY titre, id")
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let docs = sqlx::query(
        "SELECT x.liste_id, x.notice_id, n.titre FROM ent_cdi_liste_notice x
           JOIN ent_cdi_liste l ON l.etablissement_id = x.etablissement_id AND l.id = x.liste_id
           JOIN ent_cdi_notice n ON n.etablissement_id = x.etablissement_id AND n.id = x.notice_id
          WHERE x.etablissement_id = $1 AND l.proprietaire_user_id = $2 ORDER BY n.titre, x.id",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(listes
        .iter()
        .map(|l| {
            let id: Uuid = l.get(0);
            ListeDto {
                id,
                titre: l.get(1),
                documents: docs
                    .iter()
                    .filter(|d| d.get::<Uuid, _>(0) == id)
                    .map(|d| DocumentSelectionDto {
                        notice_id: d.get(1),
                        titre: d.get(2),
                        commentaire: String::new(),
                    })
                    .collect(),
            }
        })
        .collect())
}

/// `auteur` : ses seules suggestions ; `None` : toutes (modération), avec le nom de qui propose.
async fn suggestions_tx(
    c: &mut PgConnection,
    etab: Uuid,
    auteur: Option<Uuid>,
) -> Result<Vec<SuggestionDto>, EntDbError> {
    let l = sqlx::query(&format!(
        "SELECT x.id, x.titre, x.auteur_ouvrage, x.isbn, x.motif, x.statut, x.reponse,
                CASE WHEN $2::uuid IS NULL THEN {NOM_AUTEUR} END, x.cree_le
           FROM ent_cdi_suggestion x
          WHERE x.etablissement_id = $1 AND ($2::uuid IS NULL OR x.auteur_user_id = $2)
          ORDER BY (x.statut <> 'recue'), x.cree_le DESC LIMIT 500"
    ))
    .bind(etab)
    .bind(auteur)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| SuggestionDto {
            id: r.get(0),
            titre: r.get(1),
            auteur_ouvrage: r.get(2),
            isbn: r.get(3),
            motif: r.get(4),
            statut: r.get(5),
            reponse: r.get(6),
            auteur: r.get(7),
            cree_le: r.get(8),
        })
        .collect())
}

/// Sélections : les publiées pour tous les lecteurs ; les brouillons pour leur auteur et le modérateur.
async fn selections_tx(
    c: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    moderateur: bool,
    personnel: bool,
    id: Option<Uuid>,
) -> Result<Vec<SelectionDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT s.id, s.titre, s.description, s.publiee_le IS NOT NULL, ($3 OR ($4 AND s.auteur_user_id = $2)),
                (SELECT count(*) FROM ent_cdi_selection_notice x WHERE x.etablissement_id = s.etablissement_id AND x.selection_id = s.id)
           FROM ent_cdi_selection s
          WHERE s.etablissement_id = $1 AND s.retiree_le IS NULL AND ($5::uuid IS NULL OR s.id = $5)
            AND (s.publiee_le IS NOT NULL OR $3 OR ($4 AND s.auteur_user_id = $2))
          ORDER BY s.cree_le DESC LIMIT 200",
    )
    .bind(etab)
    .bind(user)
    .bind(moderateur)
    .bind(personnel)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| SelectionDto {
            id: r.get(0),
            titre: r.get(1),
            description: r.get(2),
            publiee: r.get(3),
            modifiable: r.get(4),
            documents: r.get(5),
        })
        .collect())
}

async fn notice_active(c: &mut PgConnection, etab: Uuid, notice: Uuid) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2 AND etat = 'active')")
        .bind(etab)
        .bind(notice)
        .fetch_one(c)
        .await
        .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

impl PgEnt {
    /// Personnel du CDI (`cdi.lire`), documentaliste (`cdi.cataloguer`) ou compte élève ; refusé sinon.
    pub(crate) async fn cdi_lecteur(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Lecteur, EntDbError> {
        let moderateur = self
            .a_action_etablissement(etab, user, role, Action::CdiCataloguer)
            .await?;
        let personnel = moderateur
            || self
                .a_action_etablissement(etab, user, role, Action::CdiLire)
                .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if !personnel && eleve.is_none() {
            return Err(EntDbError::Forbidden);
        }
        Ok(Lecteur {
            moderateur,
            personnel,
            eleve,
        })
    }

    pub async fn cdi_portail_profil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<ProfilPortailDto, EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let reglages = reglages_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(ProfilPortailDto {
            eleve: l.eleve.is_some(),
            moderateur: l.moderateur,
            personnel: l.personnel,
            peut_creer_selection: l.moderateur || (l.personnel && reglages.selections_personnels),
            peut_suggerer: l.personnel || reglages.suggestions_eleves,
            reglages,
        })
    }

    pub async fn cdi_portail_regler_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        r: ReglagesPortailDto,
    ) -> Result<ReglagesPortailDto, EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cdi_portail_reglage (etablissement_id, avis_actifs, avis_anonymes, suggestions_eleves,
                    selections_personnels, inscriptions_projets_personnels, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id) DO UPDATE SET avis_actifs = EXCLUDED.avis_actifs, avis_anonymes = EXCLUDED.avis_anonymes,
                    suggestions_eleves = EXCLUDED.suggestions_eleves, selections_personnels = EXCLUDED.selections_personnels,
                    inscriptions_projets_personnels = EXCLUDED.inscriptions_projets_personnels, modifie_le = now(), modifie_par = EXCLUDED.modifie_par",
        )
        .bind(etab)
        .bind(r.avis_actifs)
        .bind(r.avis_anonymes)
        .bind(r.suggestions_eleves)
        .bind(r.selections_personnels)
        .bind(r.inscriptions_projets_personnels)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Recherche du portail : titre ou auteur, disponibilité agrégée, aucune donnée d'emprunteur.
    pub async fn cdi_portail_notices_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        q: &str,
    ) -> Result<Vec<NoticePortailDto>, EntDbError> {
        self.cdi_lecteur(etab, user, role).await?;
        if q.chars().count() > 100 {
            return Err(invalide("recherche : 100 caractères au plus"));
        }
        let motif = format!("%{}%", normaliser_texte(q));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let l = sqlx::query(
            "SELECT n.id, n.titre,
                    COALESCE((SELECT string_agg(trim(concat_ws(' ', au.prenom, au.nom)), ', ' ORDER BY a.ordre)
                       FROM ent_cdi_notice_auteur a JOIN ent_cdi_autorite au ON au.etablissement_id = a.etablissement_id AND au.id = a.autorite_id
                      WHERE a.etablissement_id = n.etablissement_id AND a.notice_id = n.id), ''),
                    (SELECT count(*) FROM ent_exemplaire e WHERE e.etablissement_id = n.etablissement_id AND e.notice_id = n.id AND e.statut NOT IN ('retire', 'perdu')),
                    (SELECT count(*) FROM ent_exemplaire e WHERE e.etablissement_id = n.etablissement_id AND e.notice_id = n.id AND e.statut = 'disponible')
               FROM ent_cdi_notice n
              WHERE n.etablissement_id = $1 AND n.etat = 'active'
                AND (n.titre_normalise LIKE $2 OR EXISTS (SELECT 1 FROM ent_cdi_notice_auteur a
                        JOIN ent_cdi_autorite au ON au.etablissement_id = a.etablissement_id AND au.id = a.autorite_id
                       WHERE a.etablissement_id = n.etablissement_id AND a.notice_id = n.id AND au.nom_normalise LIKE $2))
              ORDER BY n.titre, n.id LIMIT 30",
        )
        .bind(etab)
        .bind(motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| NoticePortailDto {
                id: r.get(0),
                titre: r.get(1),
                auteurs: r.get(2),
                exemplaires: r.get(3),
                disponibles: r.get(4),
            })
            .collect())
    }

    // ── Sélections (CDI-215) ──

    pub async fn cdi_selections_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<SelectionDto>, EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let v = selections_tx(&mut tx, etab, user, l.moderateur, l.personnel, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_selection_lire_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DetailSelectionDto, EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let selection = selections_tx(&mut tx, etab, user, l.moderateur, l.personnel, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        let documents = sqlx::query(
            "SELECT x.notice_id, n.titre, x.commentaire FROM ent_cdi_selection_notice x
               JOIN ent_cdi_notice n ON n.etablissement_id = x.etablissement_id AND n.id = x.notice_id
              WHERE x.etablissement_id = $1 AND x.selection_id = $2 ORDER BY x.cree_le, x.id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| DocumentSelectionDto { notice_id: r.get(0), titre: r.get(1), commentaire: r.get(2) })
        .collect();
        tx.commit().await.map_err(db)?;
        Ok(DetailSelectionDto {
            selection,
            documents,
        })
    }

    pub async fn cdi_selection_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouvelleSelectionDto,
    ) -> Result<SelectionDto, EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        if !texte_ligne(&n.titre, 1, 200) || n.description.chars().count() > 1000 {
            return Err(invalide(
                "un titre (200 caractères au plus) et une description de 1000 caractères au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let r = reglages_tx(&mut tx, etab).await?;
        if !(l.moderateur || (l.personnel && r.selections_personnels)) {
            return Err(EntDbError::Forbidden);
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_cdi_selection (id, etablissement_id, titre, description, auteur_user_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(n.titre.trim())
            .bind(n.description.trim())
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = selections_tx(&mut tx, etab, user, l.moderateur, l.personnel, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// La sélection existe, et la session peut la modifier.
    async fn cdi_selection_modifiable(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        user: Uuid,
        l: &Lecteur,
        id: Uuid,
    ) -> Result<SelectionDto, EntDbError> {
        let s = selections_tx(tx, etab, user, l.moderateur, l.personnel, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        if s.modifiable {
            Ok(s)
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn cdi_selection_document_ajouter_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        a: AjouterDocumentDto,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        if a.commentaire.chars().count() > 300 {
            return Err(invalide("commentaire : 300 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        self.cdi_selection_modifiable(&mut tx, etab, user, &l, id)
            .await?;
        notice_active(&mut tx, etab, a.notice_id).await?;
        sqlx::query(
            "INSERT INTO ent_cdi_selection_notice (id, etablissement_id, selection_id, notice_id, commentaire) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id, selection_id, notice_id) DO UPDATE SET commentaire = EXCLUDED.commentaire",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(a.notice_id)
        .bind(a.commentaire.trim())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_selection_document_retirer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        notice: Uuid,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        self.cdi_selection_modifiable(&mut tx, etab, user, &l, id)
            .await?;
        sqlx::query("DELETE FROM ent_cdi_selection_notice WHERE etablissement_id = $1 AND selection_id = $2 AND notice_id = $3")
            .bind(etab)
            .bind(id)
            .bind(notice)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_selection_publier_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        publier: bool,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let s = self
            .cdi_selection_modifiable(&mut tx, etab, user, &l, id)
            .await?;
        if publier && s.documents == 0 {
            return Err(conflit("ajoutez au moins un document avant de publier"));
        }
        sqlx::query("UPDATE ent_cdi_selection SET publiee_le = CASE WHEN $3 THEN now() END WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(publier)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_selection_retirer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        self.cdi_selection_modifiable(&mut tx, etab, user, &l, id)
            .await?;
        sqlx::query("UPDATE ent_cdi_selection SET retiree_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    // ── Avis d'élèves (CDI-219, CDI-220, R-CDI15) ──

    /// Les avis publiés d'une notice (et eux seuls).
    pub async fn cdi_avis_publies_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        notice: Uuid,
    ) -> Result<Vec<AvisPublieDto>, EntDbError> {
        self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        if !reglages_tx(&mut tx, etab).await?.avis_actifs {
            tx.commit().await.map_err(db)?;
            return Ok(Vec::new());
        }
        let l = sqlx::query(
            "SELECT a.id, a.texte, a.coup_de_coeur,
                    CASE WHEN a.anonyme OR e.id IS NULL OR ent_eleve_confidentiel(a.etablissement_id, e.id) THEN 'Un élève'
                         ELSE concat_ws(', ', e.prenom, (SELECT c.libelle FROM ent_affectation f
                                JOIN ent_classe c ON c.etablissement_id = f.etablissement_id AND c.id = f.classe_id
                               WHERE f.etablissement_id = a.etablissement_id AND f.eleve_id = e.id
                                 AND f.date_debut <= ent_aujourdhui_etab($1)
                                 AND (f.date_fin IS NULL OR f.date_fin >= ent_aujourdhui_etab($1))
                               ORDER BY f.date_debut DESC LIMIT 1)) END
               FROM ent_cdi_avis a
               LEFT JOIN ent_eleve_compte k ON k.etablissement_id = a.etablissement_id AND k.user_id = a.auteur_user_id
               LEFT JOIN ent_eleve e ON e.etablissement_id = k.etablissement_id AND e.id = k.eleve_id
              WHERE a.etablissement_id = $1 AND a.notice_id = $2 AND a.statut = 'publie'
              ORDER BY a.coup_de_coeur DESC, a.modifie_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(notice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| AvisPublieDto {
                id: r.get(0),
                texte: r.get(1),
                coup_de_coeur: r.get(2),
                signature: r.get(3),
            })
            .collect())
    }

    /// Un élève dépose ou réécrit son avis : il repart toujours en modération.
    pub async fn cdi_avis_deposer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        notice: Uuid,
        d: DeposerAvisDto,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        if l.eleve.is_none() {
            return Err(EntDbError::Forbidden);
        }
        let texte = d.texte.trim();
        if texte.is_empty() || texte.chars().count() > 1000 {
            return Err(invalide("un avis de 1 à 1000 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let r = reglages_tx(&mut tx, etab).await?;
        if !r.avis_actifs {
            return Err(conflit(
                "les avis ne sont pas ouverts dans cet établissement",
            ));
        }
        notice_active(&mut tx, etab, notice).await?;
        sqlx::query(
            "INSERT INTO ent_cdi_avis (id, etablissement_id, notice_id, auteur_user_id, texte, coup_de_coeur, anonyme)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id, notice_id, auteur_user_id) DO UPDATE SET texte = EXCLUDED.texte,
                    coup_de_coeur = EXCLUDED.coup_de_coeur, anonyme = EXCLUDED.anonyme, statut = 'en_attente',
                    motif_refus = NULL, modere_par = NULL, modere_le = NULL, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(notice)
        .bind(user)
        .bind(texte)
        .bind(d.coup_de_coeur)
        .bind(d.anonyme && r.avis_anonymes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_mes_avis_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<AvisDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = avis_tx(&mut tx, etab, Some(user), false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// L'auteur retire son avis, publié ou non.
    pub async fn cdi_avis_supprimer_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_cdi_avis WHERE etablissement_id = $1 AND id = $2 AND auteur_user_id = $3")
            .bind(etab)
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    pub async fn cdi_avis_a_moderer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<AvisDto>, EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = avis_tx(&mut tx, etab, None, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Publier (depuis « en attente ») ou refuser avec motif (aussi pour dépublier). `texte_lu` : on ne juge que ce qu'on a lu.
    pub async fn cdi_avis_moderer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        m: ModererAvisDto,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        let motif = m.motif.trim();
        if !m.publier && !texte_ligne(motif, 1, 300) {
            return Err(invalide(
                "un refus se motive (300 caractères au plus, sur une ligne)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cdi_avis SET statut = CASE WHEN $3 THEN 'publie' ELSE 'refuse' END,
                    motif_refus = CASE WHEN $3 THEN NULL ELSE $4 END, modere_par = $5, modere_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND texte = $6
                AND (statut = 'en_attente' OR (NOT $3 AND statut = 'publie'))",
        )
        .bind(etab)
        .bind(id)
        .bind(m.publier)
        .bind(motif)
        .bind(user)
        .bind(&m.texte_lu)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(conflit(
                "cet avis a changé entre-temps : actualisez la page",
            ));
        }
        Ok(())
    }

    // ── Listes personnelles (CDI-221) : au seul propriétaire ──

    pub async fn cdi_listes_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<ListeDto>, EntDbError> {
        self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let v = listes_tx(&mut tx, etab, user).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_liste_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouvelleListeDto,
    ) -> Result<(), EntDbError> {
        self.cdi_lecteur(etab, user, role).await?;
        if !texte_ligne(&n.titre, 1, 100) {
            return Err(invalide("un nom de liste de 1 à 100 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let deja: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cdi_liste WHERE etablissement_id = $1 AND proprietaire_user_id = $2")
            .bind(etab)
            .bind(user)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja >= LISTES_MAX {
            return Err(conflit("vingt listes au plus"));
        }
        sqlx::query("INSERT INTO ent_cdi_liste (id, etablissement_id, proprietaire_user_id, titre) VALUES ($1,$2,$3,$4)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(user)
            .bind(n.titre.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// La liste d'un autre est « introuvable ».
    async fn cdi_liste_a_moi(
        tx: &mut PgConnection,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let ok: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_cdi_liste WHERE etablissement_id = $1 AND id = $2 AND proprietaire_user_id = $3 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .bind(user)
            .fetch_optional(tx)
            .await
            .map_err(db)?;
        ok.map(|_| ()).ok_or_else(introuvable)
    }

    pub async fn cdi_liste_document_ajouter_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        notice: Uuid,
    ) -> Result<(), EntDbError> {
        self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        Self::cdi_liste_a_moi(&mut tx, etab, user, id).await?;
        notice_active(&mut tx, etab, notice).await?;
        let deja: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cdi_liste_notice WHERE etablissement_id = $1 AND liste_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja >= DOCUMENTS_LISTE_MAX {
            return Err(conflit("cette liste est pleine"));
        }
        sqlx::query("INSERT INTO ent_cdi_liste_notice (id, etablissement_id, liste_id, notice_id) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(notice)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_liste_document_retirer_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
        notice: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::cdi_liste_a_moi(&mut tx, etab, user, id).await?;
        sqlx::query("DELETE FROM ent_cdi_liste_notice WHERE etablissement_id = $1 AND liste_id = $2 AND notice_id = $3")
            .bind(etab)
            .bind(id)
            .bind(notice)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_liste_supprimer_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::cdi_liste_a_moi(&mut tx, etab, user, id).await?;
        sqlx::query("DELETE FROM ent_cdi_liste WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    // ── Suggestions d'achat (CDI-222, CDI-223) ──

    pub async fn cdi_suggestions_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<SuggestionDto>, EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let v = suggestions_tx(&mut tx, etab, (!l.moderateur).then_some(user)).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_suggerer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouvelleSuggestionDto,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        if !texte_ligne(&n.titre, 1, 200)
            || n.auteur_ouvrage.chars().count() > 200
            || n.motif.chars().count() > 500
        {
            return Err(invalide(
                "un titre (200 caractères), un auteur (200) et un motif (500) au plus",
            ));
        }
        let isbn = match n.isbn.trim() {
            "" => None,
            t => Some(isbn13_depuis(t).ok_or_else(|| invalide("ISBN invalide"))?),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        if !l.personnel && !reglages_tx(&mut tx, etab).await?.suggestions_eleves {
            return Err(conflit("les suggestions des élèves ne sont pas ouvertes"));
        }
        let en_cours: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cdi_suggestion WHERE etablissement_id = $1 AND auteur_user_id = $2 AND statut = 'recue'")
            .bind(etab)
            .bind(user)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if en_cours >= 10 {
            return Err(conflit("dix suggestions attendent déjà une réponse"));
        }
        sqlx::query("INSERT INTO ent_cdi_suggestion (id, etablissement_id, auteur_user_id, titre, auteur_ouvrage, isbn, motif) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(user)
            .bind(n.titre.trim())
            .bind(n.auteur_ouvrage.trim())
            .bind(isbn)
            .bind(n.motif.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_suggestion_repondre_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        r: RepondreSuggestionDto,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        if !matches!(r.statut.as_str(), "retenue" | "refusee") {
            return Err(invalide("réponse : retenue ou refusée"));
        }
        if !texte_ligne(&r.reponse, 1, 300) {
            return Err(invalide(
                "la réponse se motive (300 caractères au plus, sur une ligne)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cdi_suggestion SET statut = $3, reponse = $4, repondu_par = $5, repondu_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut <> 'commandee'",
        )
        .bind(etab)
        .bind(id)
        .bind(&r.statut)
        .bind(r.reponse.trim())
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(conflit(
                "cette suggestion est déjà commandée ou introuvable",
            ));
        }
        Ok(())
    }

    // ── BIB13 : accès à ses propres données (CDI-256) ──

    /// Tout est déduit de la session : aucun identifiant reçu. Lisible même module fermé.
    pub async fn cdi_mes_donnees_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<MesDonneesCdiDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let personnes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND (user_id = $2 OR ($3::uuid IS NOT NULL AND eleve_id = $3))",
        )
        .bind(etab)
        .bind(user)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let prets = sqlx::query(
            "SELECT COALESCE(n.titre, 'Document'), e.code_barres, p.ouvert_le, p.echeance, p.rendu_le, p.etat
               FROM ent_pret p JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
               LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE p.etablissement_id = $1 AND p.emprunteur_personne_id = ANY($2) ORDER BY p.ouvert_le DESC LIMIT 500",
        )
        .bind(etab)
        .bind(&personnes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| MonPretDto { titre: r.get(0), code_barres: r.get(1), ouvert_le: r.get(2), echeance: r.get(3), rendu_le: r.get(4), etat: r.get(5) })
        .collect();
        let reservations: Vec<String> = sqlx::query_scalar(
            "SELECT n.titre FROM ent_reservation r JOIN ent_cdi_notice n ON n.etablissement_id = r.etablissement_id AND n.id = r.notice_id
              WHERE r.etablissement_id = $1 AND r.personne_id = ANY($2) ORDER BY r.cree_le",
        )
        .bind(etab)
        .bind(&personnes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let cartes: Vec<String> = sqlx::query_scalar(
            "SELECT c.libelle FROM ent_pret_carte k JOIN ent_pret_categorie c ON c.etablissement_id = k.etablissement_id AND c.id = k.categorie_id
              WHERE k.etablissement_id = $1 AND k.personne_id = ANY($2) AND k.revoquee_le IS NULL",
        )
        .bind(etab)
        .bind(&personnes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let manuels: Vec<String> = sqlx::query_scalar(
            "SELECT n.titre FROM ent_manuel_remise r
               JOIN ent_manuel_titre t ON t.etablissement_id = r.etablissement_id AND t.id = r.titre_id
               JOIN ent_cdi_notice n ON n.etablissement_id = t.etablissement_id AND n.id = t.notice_id
              WHERE r.etablissement_id = $1 AND r.eleve_id = $2 ORDER BY r.remis_le DESC",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let series_classe: Vec<String> = sqlx::query_scalar(
            "SELECT COALESCE(n.titre, 'Document') FROM ent_pret_serie_attribution a
               JOIN ent_exemplaire e ON e.etablissement_id = a.etablissement_id AND e.id = a.exemplaire_id
               LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE a.etablissement_id = $1 AND a.eleve_id = $2 ORDER BY a.du DESC",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let venues = sqlx::query("SELECT jour, statut FROM ent_cdi_venue WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY jour DESC LIMIT 500")
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .iter()
            .map(|r| MaVenueDto { jour: r.get(0), statut: r.get(1) })
            .collect();
        let selections: Vec<String> = sqlx::query_scalar("SELECT titre FROM ent_cdi_selection WHERE etablissement_id = $1 AND auteur_user_id = $2 ORDER BY cree_le")
            .bind(etab)
            .bind(user)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let projets: Vec<String> = sqlx::query_scalar(
            "SELECT p.titre FROM ent_cdi_projet_inscrit i JOIN ent_cdi_projet p ON p.etablissement_id = i.etablissement_id AND p.id = i.projet_id
              WHERE i.etablissement_id = $1 AND i.eleve_id = $2 ORDER BY i.cree_le",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let avis = avis_tx(&mut tx, etab, Some(user), false).await?;
        let listes = listes_tx(&mut tx, etab, user).await?;
        let suggestions = suggestions_tx(&mut tx, etab, Some(user)).await?;
        tx.commit().await.map_err(db)?;
        Ok(MesDonneesCdiDto {
            prets,
            reservations,
            cartes,
            manuels,
            series_classe,
            venues,
            avis,
            listes,
            suggestions,
            selections,
            projets,
        })
    }
}
