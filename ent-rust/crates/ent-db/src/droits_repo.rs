//! Moteur de droits paramétrables (D-017, `docs/ROLES_ET_DROITS.md`).
//!
//! Droits effectifs d'une personne dans un établissement = modèle par défaut de
//! son profil de base (`ent_membership.role`) ∪ droits des rôles qui lui sont
//! attribués (actifs à la date). Familles et élèves : jamais de rôle libre.
//! Lus à chaque requête : une modification s'applique immédiatement.

use std::collections::HashSet;

use crate::droits_ctx::accorde;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::{modele_par_defaut, Action, Portee, Role};
use serde_json::json;
use uuid::Uuid;

use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Profils dont les fils de messagerie sur un élève seraient lisibles de tout professeur de
/// l'élève tant que les boîtes à confidentialité propre (socle 16, M3) n'existent pas.
fn profil_sans_messagerie(r: Role) -> bool {
    matches!(r, Role::Infirmerie | Role::Psy)
}

fn action_messagerie_interdite(a: Action) -> bool {
    matches!(a, Action::MessagerieEleve | Action::MessagerieFilsReserves)
}

fn db(err: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("droits_repo", err))
}

/// Nombre maximal de droits par rôle et de cibles par droit (bornes).
const MAX_DROITS: usize = 64;
const MAX_CIBLES: usize = 200;

/// Un droit : action + portée (+ cibles pour la portée « désignés »).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Droit {
    pub action: Action,
    pub portee: Portee,
    pub cibles: Vec<Uuid>,
}

/// Rôle paramétré par l'établissement.
#[derive(Debug, Clone)]
pub struct RoleEtab {
    pub id: Uuid,
    pub nom: String,
    pub description: Option<String>,
    pub modele: Option<String>,
    pub droits: Vec<Droit>,
    pub membres: Vec<Uuid>,
}

/// Données d'un rôle à créer ou modifier.
#[derive(Debug, Clone)]
pub struct RoleSaisie {
    pub nom: String,
    pub description: Option<String>,
    pub modele: Option<String>,
    pub droits: Vec<Droit>,
}

impl PgEnt {
    /// Droits effectifs (modèle du profil de base + rôles attribués actifs).
    pub async fn droits_effectifs(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
    ) -> Result<Vec<Droit>, EntDbError> {
        let Some(base) = Role::parse(role_base) else {
            return Ok(Vec::new());
        };
        if !base.is_staff() {
            return Ok(Self::droits_modele(base)); // garde-fou 1 : sans base de données
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        self.droits_effectifs_conn(&mut tx, etablissement_id, user_id, role_base)
            .await
    }

    fn droits_modele(base: Role) -> Vec<Droit> {
        // « Parler à quelqu'un » : l'élève émet sa propre demande sans aucun réglage (le serveur l'admet déjà) ; il faut
        // l'annoncer, sinon les applications masquent l'écran. Ce seul droit, aucun accès au suivi.
        let mut droits = modele_par_defaut(base);
        if base == Role::Eleve
            && ent_auth::suivi_defaut_hors_personnel(base, Action::SuiviDemandeEmettre)
        {
            droits.push((Action::SuiviDemandeEmettre, Portee::Etablissement));
        }
        droits
            .into_iter()
            .map(|(action, portee)| Droit {
                action,
                portee,
                cibles: Vec::new(),
            })
            .collect()
    }

    /// Droits effectifs sur la connexion **déjà ouverte** de l'appelant (F7 : jamais de connexion supplémentaire dans une
    /// transaction ouverte ; la connexion est déjà posée sur l'établissement).
    pub(crate) async fn droits_effectifs_conn(
        &self,
        conn: &mut sqlx::PgConnection,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
    ) -> Result<Vec<Droit>, EntDbError> {
        self.droits_effectifs_le_conn(conn, etablissement_id, user_id, role_base, None)
            .await
    }

    /// Les mêmes droits à un `jour` donné (aujourd'hui si absent) : dit si un droit daté dure encore ce jour-là.
    async fn droits_effectifs_le_conn(
        &self,
        conn: &mut sqlx::PgConnection,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<Droit>, EntDbError> {
        crate::tenant_tx::verifier_connexion_etablissement(
            &mut *conn,
            etablissement_id,
            "droits_effectifs_conn",
        )
        .await;
        let Some(base) = Role::parse(role_base) else {
            return Ok(Vec::new());
        };
        let mut droits: Vec<Droit> = modele_par_defaut(base)
            .into_iter()
            .map(|(action, portee)| Droit {
                action,
                portee,
                cibles: Vec::new(),
            })
            .collect();
        if !base.is_staff() {
            return Ok(droits); // garde-fou 1 : familles et élèves hors rôles libres
        }
        let sans_messagerie = profil_sans_messagerie(base);
        // Bord de journée dans le fuseau de l'établissement (et non en UTC) : une attribution qui
        // finit le 31 août s'éteint le soir du 31 août à l'heure locale. Les lignes closes
        // (retrait, modification) ne donnent plus aucun droit, même dans leurs dates.
        let jour = match jour {
            Some(j) => j,
            None => {
                self.aujourdhui_etablissement_conn(&mut *conn, etablissement_id)
                    .await?
            }
        };
        let rows: Vec<(String, String, Vec<Uuid>)> = sqlx::query_as(
            "SELECT d.action, d.portee,
                    CASE WHEN d.portee = 'mon_perimetre'
                         THEN coalesce((SELECT array_agg(DISTINCT c.cible_id) FROM ent_attribution_cible c
                                         WHERE c.attribution_id = a.id AND c.etablissement_id = a.etablissement_id
                                           AND c.annule_le IS NULL AND c.du <= $3 AND (c.au IS NULL OR c.au >= $3)),
                                       ARRAY[]::uuid[])
                         ELSE d.cibles END
               FROM ent_role_attribution a
               JOIN ent_role_droit d
                 ON d.role_id = a.role_id AND d.etablissement_id = a.etablissement_id
              WHERE a.etablissement_id = $1 AND a.user_id = $2
                AND a.clos_le IS NULL
                AND a.debut <= $3 AND (a.fin IS NULL OR a.fin >= $3)",
        )
        .bind(etablissement_id)
        .bind(user_id)
        .bind(jour)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (a, p, cibles) in rows {
            // Codes inconnus (catalogue réduit depuis) : ignorés, jamais élargis.
            if let (Some(action), Some(portee)) = (Action::parse(&a), Portee::parse(&p)) {
                droits.push(Droit {
                    action,
                    portee,
                    cibles,
                });
            }
        }
        // S2-5 (ADM-04) : délégations datées en cours. Lues à chaque requête : la date de
        // fin suffit à les éteindre, sans tâche de fond.
        droits.extend(
            self.droits_delegues_conn(&mut *conn, etablissement_id, user_id, jour)
                .await?,
        );
        if sans_messagerie {
            // M0b (D28) : garde appliquée à la lecture, quelle que soit l'origine du droit
            // (rôle attribué avant la garde, délégation).
            droits.retain(|d| !action_messagerie_interdite(d.action));
        }
        Ok(droits)
    }

    /// L'acteur a-t-il l'action sur l'établissement entier ?
    pub async fn a_action_etablissement(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
        action: Action,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .droits_effectifs(etablissement_id, user_id, role_base)
            .await?
            .iter()
            .any(|d| accorde(d.action, action) && d.portee == Portee::Etablissement))
    }

    /// Comme [`Self::a_action_etablissement`], sur la connexion **déjà ouverte** de l'appelant (aucune connexion
    /// supplémentaire dans une transaction ouverte ; la connexion vient de `TenantTx::begin(.., etablissement_id)`).
    /// Résultat strictement identique.
    pub(crate) async fn a_action_etablissement_conn(
        &self,
        conn: &mut sqlx::PgConnection,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
        action: Action,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .droits_effectifs_conn(conn, etablissement_id, user_id, role_base)
            .await?
            .iter()
            .any(|d| accorde(d.action, action) && d.portee == Portee::Etablissement))
    }

    /// L'acteur peut-il exercer `action` sur cet élève ? (union des portées)
    pub async fn autoriser_eleve(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
        action: Action,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let jour = self.aujourdhui_etablissement(etablissement_id).await?;
        self.autoriser_eleve_le(etablissement_id, user_id, role_base, action, eleve_id, jour)
            .await
    }

    /// Comme [`Self::autoriser_eleve`], mais le jour des **liens avec l'élève** (suivi par classe, groupes, portées
    /// désignées, lecture seule) est celui que donne l'appelant : pour les gestes dont le jour de référence est explicite
    /// (évaluations V5). **Ce n'est pas une fonction sans horloge** : `droits_effectifs` lit encore le jour de
    /// l'établissement (`aujourdhui_etablissement`) pour décider si une attribution de rôle, une cible de périmètre ou
    /// une délégation est **en cours aujourd'hui**. Un test qui fixe `jour` doit donc donner à l'attribution un rôle
    /// valide à la date réelle (début passé, fin ouverte), et ne fixer que le lien avec l'élève.
    pub(crate) async fn autoriser_eleve_le(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
        action: Action,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let droits = self
            .droits_effectifs(etablissement_id, user_id, role_base)
            .await?;
        let mut designes: Vec<Uuid> = Vec::new();
        let (mut classes, mut groupes) = (false, false);
        for d in droits.iter().filter(|d| accorde(d.action, action)) {
            match d.portee {
                Portee::Etablissement => return Ok(true),
                Portee::MesClasses => classes = true,
                Portee::MesGroupes => groupes = true,
                Portee::Designes | Portee::MonPerimetre | Portee::SitesDesignes => {
                    designes.extend(d.cibles.iter().copied())
                }
                Portee::Moi => {}
            }
        }
        if classes
            && self
                .prof_suit_eleve_le(etablissement_id, user_id, eleve_id, jour)
                .await?
            // Lot P4 : pour une SAISIE, une intervention sans saisie effective (assistant, titulaire
            // pendant une suppléance…) ne suffit pas : lecture seule.
            && !(action.est_saisie_enseignement()
                && self
                    .eleve_en_lecture_seule(etablissement_id, user_id, eleve_id, jour)
                    .await?)
        {
            return Ok(true);
        }
        if groupes
            && self
                .eleve_dans_groupes_de(etablissement_id, user_id, eleve_id, jour)
                .await?
        {
            return Ok(true);
        }
        if !designes.is_empty()
            && self
                .eleve_dans_cibles(etablissement_id, &designes, eleve_id, jour)
                .await?
        {
            return Ok(true);
        }
        Ok(false)
    }

    /// Élèves sur lesquels l'acteur peut exercer `action` : `None` = tout
    /// l'établissement ; sinon l'ensemble (filtre des listes).
    pub async fn eleves_autorises(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
        action: Action,
    ) -> Result<Option<HashSet<Uuid>>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        self.eleves_autorises_conn(&mut tx, etablissement_id, user_id, role_base, action)
            .await
    }

    /// Même calcul sur la connexion **déjà ouverte** de l'appelant (F7).
    pub(crate) async fn eleves_autorises_conn(
        &self,
        conn: &mut sqlx::PgConnection,
        etablissement_id: Uuid,
        user_id: Uuid,
        role_base: &str,
        action: Action,
    ) -> Result<Option<HashSet<Uuid>>, EntDbError> {
        let droits = self
            .droits_effectifs_conn(&mut *conn, etablissement_id, user_id, role_base)
            .await?;
        let jour = self
            .aujourdhui_etablissement_conn(&mut *conn, etablissement_id)
            .await?;
        let mut ens: HashSet<Uuid> = HashSet::new();
        let mut designes: Vec<Uuid> = Vec::new();
        let (mut classes, mut groupes) = (false, false);
        for d in droits.iter().filter(|d| accorde(d.action, action)) {
            match d.portee {
                Portee::Etablissement => return Ok(None),
                Portee::MesClasses => classes = true,
                Portee::MesGroupes => groupes = true,
                Portee::Designes | Portee::MonPerimetre | Portee::SitesDesignes => {
                    designes.extend(d.cibles.iter().copied())
                }
                Portee::Moi => {}
            }
        }
        if classes {
            ens.extend(
                self.eleves_suivis_par_prof_conn(&mut *conn, etablissement_id, user_id, jour)
                    .await?,
            );
            if action.est_saisie_enseignement() {
                for e in self
                    .eleves_en_lecture_seule_du_prof_conn(
                        &mut *conn,
                        etablissement_id,
                        user_id,
                        jour,
                    )
                    .await?
                {
                    ens.remove(&e);
                }
            }
        }
        if groupes || !designes.is_empty() {
            let rows: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT a.eleve_id
                   FROM ent_affectation a
                  WHERE a.etablissement_id = $1
                    AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)
                    AND NOT EXISTS (SELECT 1 FROM ent_eleve es WHERE es.id = a.eleve_id AND es.etablissement_id = a.etablissement_id
                                   AND es.date_sortie IS NOT NULL AND es.date_sortie <= $4)
                    AND (($2 AND a.groupe_id IN (SELECT r.groupe_id FROM ent_groupe_responsable r
                                                  WHERE r.etablissement_id = $1 AND r.user_id = $3
                                                    AND r.du <= $4 AND (r.au IS NULL OR r.au >= $4)
                                                    AND EXISTS (SELECT 1 FROM ent_groupe gd WHERE gd.id = r.groupe_id
                                                                 AND gd.etablissement_id = r.etablissement_id AND gd.ouvre_droits)))
                         OR a.classe_id = ANY($5) OR a.groupe_id = ANY($5) OR a.eleve_id = ANY($5)
                         OR EXISTS (SELECT 1 FROM ent_classe c
                                     WHERE c.id = a.classe_id AND c.etablissement_id = a.etablissement_id
                                       AND (c.site_id = ANY($5) OR c.niveau_id = ANY($5))))",
            )
            .bind(etablissement_id)
            .bind(groupes)
            .bind(user_id)
            .bind(jour)
            .bind(&designes)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            ens.extend(rows.into_iter().map(|(id,)| id));
        }
        Ok(Some(ens))
    }

    async fn eleve_dans_groupes_de(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (
               SELECT 1 FROM ent_affectation a
                 JOIN ent_groupe_responsable r
                   ON r.groupe_id = a.groupe_id AND r.etablissement_id = a.etablissement_id
                WHERE a.etablissement_id = $1 AND r.user_id = $2 AND a.eleve_id = $3
                  AND r.du <= $4 AND (r.au IS NULL OR r.au >= $4)
                  AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)
                  AND EXISTS (SELECT 1 FROM ent_groupe gd WHERE gd.id = r.groupe_id
                               AND gd.etablissement_id = r.etablissement_id AND gd.ouvre_droits)
                  AND NOT EXISTS (SELECT 1 FROM ent_eleve es WHERE es.id = a.eleve_id AND es.etablissement_id = a.etablissement_id
                                   AND es.date_sortie IS NOT NULL AND es.date_sortie <= $4))",
        )
        .bind(etablissement_id)
        .bind(user_id)
        .bind(eleve_id)
        .bind(jour)
        .fetch_one(&mut *TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(ok)
    }

    async fn eleve_dans_cibles(
        &self,
        etablissement_id: Uuid,
        cibles: &[Uuid],
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (
               SELECT 1 FROM ent_affectation a
                WHERE a.etablissement_id = $1 AND a.eleve_id = $3
                  AND (a.classe_id = ANY($2) OR a.groupe_id = ANY($2) OR a.eleve_id = ANY($2)
                       OR EXISTS (SELECT 1 FROM ent_classe c
                                   WHERE c.id = a.classe_id AND c.etablissement_id = a.etablissement_id
                                     AND (c.site_id = ANY($2) OR c.niveau_id = ANY($2))))
                  AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)
                  AND NOT EXISTS (SELECT 1 FROM ent_eleve es WHERE es.id = a.eleve_id AND es.etablissement_id = a.etablissement_id
                                   AND es.date_sortie IS NOT NULL AND es.date_sortie <= $4))",
        )
        .bind(etablissement_id)
        .bind(cibles)
        .bind(eleve_id)
        .bind(jour)
        .fetch_one(&mut *TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(ok)
    }

    // ───────────────────────────── Administration ─────────────────────────────

    /// Rôles de l'établissement (droits et membres). Lecture : `roles.gerer`.
    pub async fn list_roles_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
    ) -> Result<Vec<RoleEtab>, EntDbError> {
        self.exiger_roles_gerer(etablissement_id, actor_user_id, actor_role)
            .await?;
        self.lire_roles(etablissement_id, None).await
    }

    async fn lire_roles(
        &self,
        etablissement_id: Uuid,
        un: Option<Uuid>,
    ) -> Result<Vec<RoleEtab>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let roles: Vec<(Uuid, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT id, nom, description, modele FROM ent_role
              WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR id = $2)
              ORDER BY lower(nom)",
        )
        .bind(etablissement_id)
        .bind(un)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(roles.len());
        for (id, nom, description, modele) in roles {
            let droits: Vec<(String, String, Vec<Uuid>)> = sqlx::query_as(
                "SELECT action, portee, cibles FROM ent_role_droit
                  WHERE etablissement_id = $1 AND role_id = $2 ORDER BY action, portee",
            )
            .bind(etablissement_id)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let membres: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT user_id FROM ent_role_attribution
                  WHERE etablissement_id = $1 AND role_id = $2 AND clos_le IS NULL
                  GROUP BY user_id ORDER BY min(created_at)",
            )
            .bind(etablissement_id)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(RoleEtab {
                id,
                nom,
                description,
                modele,
                droits: droits
                    .into_iter()
                    .filter_map(|(a, p, cibles)| {
                        Some(Droit {
                            action: Action::parse(&a)?,
                            portee: Portee::parse(&p)?,
                            cibles,
                        })
                    })
                    .collect(),
                membres: membres.into_iter().map(|(u,)| u).collect(),
            });
        }
        Ok(out)
    }

    /// Crée un rôle (garde-fous : `roles.gerer`, droits valides, pas d'escalade).
    pub async fn creer_role_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        saisie: RoleSaisie,
    ) -> Result<RoleEtab, EntDbError> {
        let saisie = self
            .valider_saisie(etablissement_id, actor_user_id, actor_role, saisie)
            .await?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_role (id, etablissement_id, nom, description, modele, created_by_user_id)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etablissement_id)
        .bind(&saisie.nom)
        .bind(&saisie.description)
        .bind(&saisie.modele)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        ecrire_droits(&mut tx, etablissement_id, id, &saisie.droits).await?;
        tx.commit().await.map_err(db)?;
        self.journal_role(
            etablissement_id,
            actor_user_id,
            actor_role,
            "role_cree",
            id,
            &saisie,
        )
        .await;
        self.role_par_id(etablissement_id, id).await
    }

    /// Remplace nom, description et droits d'un rôle (mêmes garde-fous).
    pub async fn modifier_role_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        role_id: Uuid,
        saisie: RoleSaisie,
    ) -> Result<RoleEtab, EntDbError> {
        let saisie = self
            .valider_saisie(etablissement_id, actor_user_id, actor_role, saisie)
            .await?;
        // L'acteur doit aussi couvrir les droits actuels (on ne retire pas ce
        // qu'on ne pourrait pas donner : évite de neutraliser un rôle supérieur).
        let actuel = self.role_par_id(etablissement_id, role_id).await?;
        self.exiger_couverture(etablissement_id, actor_user_id, actor_role, &actuel.droits)
            .await?;
        // Ce qu'on ajoute vaut pour tous les porteurs du rôle, sans date : un droit temporaire ne suffit pas.
        let ajoutes: Vec<Droit> = saisie
            .droits
            .iter()
            .filter(|d| Self::couverts(&actuel.droits, std::slice::from_ref(d)).is_err())
            .cloned()
            .collect();
        self.exiger_couverture_periode(
            etablissement_id,
            actor_user_id,
            actor_role,
            &ajoutes,
            None,
            None,
        )
        .await?;
        // Ajouter un droit de secret professionnel à un rôle que l'on porte reviendrait à se l'accorder.
        let habilite = Role::parse(actor_role) == Some(Role::Direction);
        let ajoute_secret = saisie.droits.iter().any(|d| {
            (d.action.est_secret_professionnel()
                || (habilite && d.action.est_habilitable_par_la_direction()))
                && !actuel
                    .droits
                    .iter()
                    .any(|x| x.action == d.action && x.portee.couvre(d.portee))
        });
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        if ajoute_secret {
            let porte: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_role_attribution
                                 WHERE etablissement_id = $1 AND role_id = $2 AND user_id = $3 AND clos_le IS NULL)",
            )
            .bind(etablissement_id)
            .bind(role_id)
            .bind(actor_user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if porte {
                return Err(EntDbError::Forbidden);
            }
        }
        let res = sqlx::query(
            "UPDATE ent_role SET nom = $3, description = $4, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(role_id)
        .bind(&saisie.nom)
        .bind(&saisie.description)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if res.rows_affected() == 0 {
            return Err(DomainError::NotFound.into());
        }
        sqlx::query("DELETE FROM ent_role_droit WHERE etablissement_id = $1 AND role_id = $2")
            .bind(etablissement_id)
            .bind(role_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        ecrire_droits(&mut tx, etablissement_id, role_id, &saisie.droits).await?;
        tx.commit().await.map_err(db)?;
        self.journal_role(
            etablissement_id,
            actor_user_id,
            actor_role,
            "role_modifie",
            role_id,
            &saisie,
        )
        .await;
        self.role_par_id(etablissement_id, role_id).await
    }

    /// Supprime un rôle (et ses attributions). L'acteur doit couvrir ses droits.
    pub async fn supprimer_role_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        role_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_roles_gerer(etablissement_id, actor_user_id, actor_role)
            .await?;
        let actuel = self.role_par_id(etablissement_id, role_id).await?;
        self.exiger_couverture(etablissement_id, actor_user_id, actor_role, &actuel.droits)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query("DELETE FROM ent_role WHERE etablissement_id = $1 AND id = $2")
            .bind(etablissement_id)
            .bind(role_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            actor_role,
            "role_supprime",
            "Suppression d'un rôle",
            json!({ "role_id": role_id.to_string(), "nom": actuel.nom }),
        )
        .await;
        Ok(())
    }

    /// Attribue un rôle à un **personnel** de l'établissement (jamais à une famille ou un élève),
    /// à compter d'aujourd'hui, avec date de fin facultative. Voir
    /// [`Self::attribuer_role_periode_for_actor`].
    pub async fn attribuer_role_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        role_id: Uuid,
        user_id: Uuid,
        fin: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        self.attribuer_role_periode_for_actor(
            etablissement_id,
            actor_user_id,
            actor_role,
            role_id,
            user_id,
            None,
            fin,
        )
        .await
    }

    /// Attribue un rôle sur une **période** : début éventuellement futur (préparer la rentrée), fin
    /// facultative. Socle 6, lot P0 :
    /// * une attribution est une ligne identifiée, **jamais écrasée** ;
    /// * redonner un rôle déjà actif **sans nouveau début** modifie sa fin : l'ancienne ligne est
    ///   closée (conservée dans l'historique) et une nouvelle la remplace, début inchangé ;
    /// * toute autre période qui chevauche une attribution non close est refusée (409) ;
    /// * le début ne peut pas être passé (jour de l'établissement) ni dépasser trois ans.
    #[allow(clippy::too_many_arguments)]
    pub async fn attribuer_role_periode_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        role_id: Uuid,
        user_id: Uuid,
        debut: Option<NaiveDate>,
        fin: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        self.exiger_roles_gerer(etablissement_id, actor_user_id, actor_role)
            .await?;
        let role = self.role_par_id(etablissement_id, role_id).await?;
        self.exiger_couverture_periode(
            etablissement_id,
            actor_user_id,
            actor_role,
            &role.droits,
            debut,
            fin,
        )
        .await?;
        let habilite = Role::parse(actor_role) == Some(Role::Direction);
        if user_id == actor_user_id
            && role.droits.iter().any(|d| {
                d.action.est_secret_professionnel()
                    || (habilite && d.action.est_habilitable_par_la_direction())
            })
        {
            return Err(EntDbError::Forbidden);
        }
        let base = self
            .auth_repo()
            .role_in(etablissement_id, user_id)
            .await?
            .and_then(|r| Role::parse(&r));
        match base {
            Some(r) if r.is_staff() => {}
            Some(_) => return Err(DomainError::ValeurInvalide.into()), // garde-fou 1
            None => return Err(DomainError::NotFound.into()),
        }
        // M0b (D28) : jamais de droit de messagerie sur les élèves pour un profil santé ou
        // psychologue avant les boîtes à confidentialité propre (M3).
        if base.is_some_and(profil_sans_messagerie)
            && role
                .droits
                .iter()
                .any(|d| action_messagerie_interdite(d.action))
        {
            return Err(DomainError::ValeurInvalide.into());
        }
        let aujourdhui = self.aujourdhui_etablissement(etablissement_id).await?;
        let debut_explicite = debut;
        let debut = debut.unwrap_or(aujourdhui);
        if debut < aujourdhui
            || debut > aujourdhui + chrono::Duration::days(365 * 3)
            || fin.is_some_and(|f| f < debut)
        {
            return Err(DomainError::ValeurInvalide.into());
        }

        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        // Une attribution non close dont les dates chevauchent la période demandée.
        let existante: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT id, debut FROM ent_role_attribution
              WHERE etablissement_id = $1 AND role_id = $2 AND user_id = $3
                AND clos_le IS NULL
                AND daterange(debut, fin, '[]') && daterange($4, $5, '[]')
              FOR UPDATE",
        )
        .bind(etablissement_id)
        .bind(role_id)
        .bind(user_id)
        .bind(debut)
        .bind(fin)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (debut_final, source, source_ref) = match existante {
            None => (debut, "manuelle", None),
            // Re-attribution « maintenant » d'un rôle déjà en cours : modification de la fin.
            Some((id, debut_existant))
                if debut_explicite.is_none() && debut_existant <= aujourdhui =>
            {
                sqlx::query(
                    "UPDATE ent_role_attribution SET clos_le = now(), clos_par_user_id = $3
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etablissement_id)
                .bind(id)
                .bind(actor_user_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (debut_existant, "modification", Some(id))
            }
            Some(_) => {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "Ce rôle est déjà attribué à cette personne sur tout ou partie de cette période.",
                ));
            }
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_role_attribution
                 (id, role_id, etablissement_id, user_id, debut, fin, attribue_par_user_id,
                  source, source_ref)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(role_id)
        .bind(etablissement_id)
        .bind(user_id)
        .bind(debut_final)
        .bind(fin)
        .bind(actor_user_id)
        .bind(source)
        .bind(source_ref)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            // 23P01 : la contrainte d'exclusion a refusé un chevauchement (course entre deux
            // attributions simultanées) → même réponse qu'un chevauchement détecté plus haut.
            if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01")) {
                EntDbError::Refus(
                    RefusMetier::Conflit,
                    "Ce rôle est déjà attribué à cette personne sur tout ou partie de cette période.",
                )
            } else {
                db(e)
            }
        })?;
        tx.commit().await.map_err(db)?;
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            actor_role,
            "role_attribue",
            "Attribution d'un rôle",
            json!({ "attribution_id": id.to_string(), "role_id": role_id.to_string(),
                    "user_id": user_id.to_string(),
                    "debut": debut_final.to_string(),
                    "fin": fin.map(|d| d.to_string()), "source": source }),
        )
        .await;
        Ok(())
    }

    /// Retire un rôle à une personne. Les attributions non closes (en cours ou futures) sont
    /// **closes**, pas effacées : l'historique répond à « qui avait ce rôle le 12 mars ? ». Les
    /// droits cessent immédiatement.
    pub async fn retirer_role_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        role_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool, EntDbError> {
        self.exiger_roles_gerer(etablissement_id, actor_user_id, actor_role)
            .await?;
        let role = self.role_par_id(etablissement_id, role_id).await?;
        self.exiger_couverture(etablissement_id, actor_user_id, actor_role, &role.droits)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let res = sqlx::query(
            "UPDATE ent_role_attribution SET clos_le = now(), clos_par_user_id = $4
              WHERE etablissement_id = $1 AND role_id = $2 AND user_id = $3 AND clos_le IS NULL",
        )
        .bind(etablissement_id)
        .bind(role_id)
        .bind(user_id)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if res.rows_affected() > 0 {
            self.audit_compte(
                etablissement_id,
                actor_user_id,
                actor_role,
                "role_retire",
                "Retrait d'un rôle",
                json!({ "role_id": role_id.to_string(), "user_id": user_id.to_string(),
                        "attributions_closes": res.rows_affected() }),
            )
            .await;
        }
        Ok(res.rows_affected() > 0)
    }

    /// Fixe les responsables d'un groupe ou atelier (personnels de l'établissement).
    pub async fn definir_responsables_groupe_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        groupe_id: Uuid,
        responsables: &[Uuid],
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.exiger_roles_gerer(etablissement_id, actor_user_id, actor_role)
            .await?;
        if responsables.len() > MAX_CIBLES {
            return Err(DomainError::ValeurInvalide.into());
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_groupe WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etablissement_id)
        .bind(groupe_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(DomainError::NotFound.into());
        }
        let mut uniques: Vec<Uuid> = Vec::new();
        for u in responsables {
            let base = self
                .auth_repo()
                .role_in(etablissement_id, *u)
                .await?
                .and_then(|r| Role::parse(&r));
            if !base.is_some_and(|r| r.is_staff()) {
                return Err(DomainError::ValeurInvalide.into());
            }
            if !uniques.contains(u) {
                uniques.push(*u);
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        // Lot P5 : remplacement en bloc SANS perdre l'historique. Les responsabilités actives qui ne sont plus
        // dans la liste se terminent la veille ; celles qui commençaient aujourd'hui ou plus tard sont closes à
        // période vide (`au = du - 1`, migration 7299), jamais supprimées. Les nouveaux responsables commencent
        // aujourd'hui, au jour de l'établissement.
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
            .bind(etablissement_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_groupe_responsable SET au = du - 1, termine_par_user_id = $5
              WHERE etablissement_id = $1 AND groupe_id = $2 AND du >= $3
                AND (au IS NULL OR (au >= $3 AND au >= du)) AND NOT (user_id = ANY($4))",
        )
        .bind(etablissement_id)
        .bind(groupe_id)
        .bind(jour)
        .bind(&uniques)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_groupe_responsable SET au = $3 - 1, termine_par_user_id = $5
              WHERE etablissement_id = $1 AND groupe_id = $2 AND du < $3
                AND (au IS NULL OR au >= $3) AND NOT (user_id = ANY($4))",
        )
        .bind(etablissement_id)
        .bind(groupe_id)
        .bind(jour)
        .bind(&uniques)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for u in &uniques {
            sqlx::query(
                "INSERT INTO ent_groupe_responsable (groupe_id, etablissement_id, user_id, du)
                 SELECT $1, $2, $3, $4
                  WHERE NOT EXISTS (SELECT 1 FROM ent_groupe_responsable r
                                     WHERE r.etablissement_id = $2 AND r.groupe_id = $1 AND r.user_id = $3
                                       AND r.du <= $4 AND (r.au IS NULL OR r.au >= $4))",
            )
            .bind(groupe_id)
            .bind(etablissement_id)
            .bind(u)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            actor_role,
            "groupe_responsables",
            "Responsables d'un groupe ou atelier",
            json!({ "groupe_id": groupe_id.to_string(),
                    "responsables": uniques.iter().map(|u| u.to_string()).collect::<Vec<_>>() }),
        )
        .await;
        Ok(uniques)
    }

    // ───────────────────────────── Garde-fous ─────────────────────────────

    async fn exiger_roles_gerer(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(
                etablissement_id,
                actor_user_id,
                actor_role,
                Action::RolesGerer,
            )
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Anti-escalade (garde-fou 2) : chaque droit doit être couvert par ceux de
    /// l'acteur. Le profil Admin est exempté.
    pub(crate) async fn exiger_couverture(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        droits: &[Droit],
    ) -> Result<(), EntDbError> {
        if Role::parse(actor_role) == Some(Role::Admin) {
            return Ok(());
        }
        let miens = self
            .droits_effectifs(etablissement_id, actor_user_id, actor_role)
            .await?;
        Self::couverts(&miens, &Self::hors_habilitation(actor_role, droits))
    }

    /// La direction habilite certains droits qu'elle ne détient pas (comptoir du CDI) : ils sortent du contrôle de
    /// couverture pour elle seule. L'attribution à soi-même reste refusée par l'appelant.
    fn hors_habilitation(actor_role: &str, droits: &[Droit]) -> Vec<Droit> {
        let direction = Role::parse(actor_role) == Some(Role::Direction);
        droits
            .iter()
            .filter(|d| !(direction && d.action.est_habilitable_par_la_direction()))
            .cloned()
            .collect()
    }

    /// Comme [`Self::exiger_couverture`], et l'acteur doit détenir ces droits du début à la fin de ce qu'il transmet : un
    /// droit temporaire ne se donne pas au-delà de sa propre durée. `fin` absente : sans limite.
    pub(crate) async fn exiger_couverture_periode(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        droits: &[Droit],
        debut: Option<NaiveDate>,
        fin: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        self.exiger_couverture(etablissement_id, actor_user_id, actor_role, droits)
            .await?;
        let droits = &Self::hors_habilitation(actor_role, droits)[..];
        let sur_modele = Role::parse(actor_role).is_some_and(|r| {
            r == Role::Admin || Self::couverts(&Self::droits_modele(r), droits).is_ok()
        });
        if sur_modele {
            return Ok(());
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let sans_fin = NaiveDate::from_ymd_opt(9999, 12, 31);
        for jour in [debut, fin.or(sans_fin)].into_iter().flatten() {
            let miens = self
                .droits_effectifs_le_conn(
                    &mut tx,
                    etablissement_id,
                    actor_user_id,
                    actor_role,
                    Some(jour),
                )
                .await?;
            if Self::couverts(&miens, droits).is_err() {
                return Err(EntDbError::Refus(
                    RefusMetier::Interdit,
                    "Vous ne détenez ce droit que pour une durée limitée : choisissez une fin qui ne la dépasse pas.",
                ));
            }
        }
        Ok(())
    }

    fn couverts(miens: &[Droit], droits: &[Droit]) -> Result<(), EntDbError> {
        for d in droits {
            let couvert = miens.iter().any(|m| {
                m.action == d.action
                    && m.portee.couvre(d.portee)
                    && (m.portee == Portee::Etablissement
                        || !matches!(d.portee, Portee::Designes | Portee::SitesDesignes)
                        || d.cibles.iter().all(|c| m.cibles.contains(c)))
            });
            if !couvert {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(())
    }

    async fn valider_saisie(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        saisie: RoleSaisie,
    ) -> Result<RoleSaisie, EntDbError> {
        self.exiger_roles_gerer(etablissement_id, actor_user_id, actor_role)
            .await?;
        let nom: String = saisie
            .nom
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        if nom.is_empty() || nom.chars().count() > 80 {
            return Err(DomainError::ValeurInvalide.into());
        }
        let description = saisie
            .description
            .map(|d| {
                d.trim()
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .take(500)
                    .collect::<String>()
            })
            .filter(|d| !d.is_empty());
        if saisie.droits.len() > MAX_DROITS {
            return Err(DomainError::ValeurInvalide.into());
        }
        let mut droits: Vec<Droit> = Vec::new();
        for d in saisie.droits {
            if !d.action.portees_admises().contains(&d.portee) {
                return Err(DomainError::ValeurInvalide.into());
            }
            // Socle 13, lot D0 (contre-revue M8, R511-14) : prononcer une sanction reste au profil direction ;
            // aucun rôle libre ne porte cette action.
            if d.action == Action::SanctionsPrononcer {
                return Err(DomainError::ValeurInvalide.into());
            }
            let mut cibles = d.cibles.clone();
            cibles.sort();
            cibles.dedup();
            if d.portee == Portee::SitesDesignes {
                // Lot P4 : les cibles doivent être des SITES de cet établissement.
                if cibles.is_empty() || cibles.len() > MAX_CIBLES {
                    return Err(DomainError::ValeurInvalide.into());
                }
                let (n,): (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ent_site WHERE etablissement_id = $1 AND id = ANY($2)",
                )
                .bind(etablissement_id)
                .bind(&cibles)
                .fetch_one(
                    &mut *TenantTx::begin(self.pool(), etablissement_id)
                        .await
                        .map_err(db)?,
                )
                .await
                .map_err(db)?;
                if n as usize != cibles.len() {
                    return Err(DomainError::ValeurInvalide.into());
                }
            } else if d.portee == Portee::Designes {
                if cibles.is_empty() || cibles.len() > MAX_CIBLES {
                    return Err(DomainError::ValeurInvalide.into());
                }
                // Les cibles doivent être des classes, groupes, sites ou niveaux de CET
                // établissement (Q-E9 : un secrétariat de site, un référent de niveau).
                let (n,): (i64,) = sqlx::query_as(
                    "SELECT (SELECT count(*) FROM ent_classe WHERE etablissement_id = $1 AND id = ANY($2))
                          + (SELECT count(*) FROM ent_groupe WHERE etablissement_id = $1 AND id = ANY($2))
                          + (SELECT count(*) FROM ent_site WHERE etablissement_id = $1 AND id = ANY($2))
                          + (SELECT count(*) FROM ent_niveau WHERE etablissement_id = $1 AND id = ANY($2))",
                )
                .bind(etablissement_id)
                .bind(&cibles)
                .fetch_one(&mut *TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?)
                .await
                .map_err(db)?;
                if n as usize != cibles.len() {
                    return Err(DomainError::ValeurInvalide.into());
                }
            } else {
                cibles.clear();
            }
            if !droits
                .iter()
                .any(|x| x.action == d.action && x.portee == d.portee)
            {
                droits.push(Droit {
                    action: d.action,
                    portee: d.portee,
                    cibles,
                });
            }
        }
        // M0b (D28) : un rôle modelé sur un profil santé ou psychologue ne reçoit pas ces droits.
        if saisie
            .modele
            .as_deref()
            .and_then(Role::parse)
            .is_some_and(profil_sans_messagerie)
            && droits.iter().any(|d| action_messagerie_interdite(d.action))
        {
            return Err(DomainError::ValeurInvalide.into());
        }
        self.exiger_couverture(etablissement_id, actor_user_id, actor_role, &droits)
            .await?;
        Ok(RoleSaisie {
            nom,
            description,
            modele: saisie.modele.filter(|m| Role::parse(m).is_some()),
            droits,
        })
    }

    async fn role_par_id(&self, etablissement_id: Uuid, id: Uuid) -> Result<RoleEtab, EntDbError> {
        self.lire_roles(etablissement_id, Some(id))
            .await?
            .into_iter()
            .next()
            .ok_or(DomainError::NotFound.into())
    }

    async fn journal_role(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        action: &str,
        role_id: Uuid,
        saisie: &RoleSaisie,
    ) {
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            actor_role,
            action,
            "Rôle paramétré",
            json!({
                "role_id": role_id.to_string(),
                "nom": saisie.nom,
                "droits": saisie.droits.iter().map(|d| json!({
                    "action": d.action.code(),
                    "portee": d.portee.code(),
                    "cibles": d.cibles.iter().map(|c| c.to_string()).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            }),
        )
        .await;
    }
}

async fn ecrire_droits(
    tx: &mut crate::tenant_tx::TenantTx<'_>,
    etablissement_id: Uuid,
    role_id: Uuid,
    droits: &[Droit],
) -> Result<(), EntDbError> {
    for d in droits {
        sqlx::query(
            "INSERT INTO ent_role_droit (role_id, etablissement_id, action, portee, cibles)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(role_id)
        .bind(etablissement_id)
        .bind(d.action.code())
        .bind(d.portee.code())
        .bind(&d.cibles)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    Ok(())
}
