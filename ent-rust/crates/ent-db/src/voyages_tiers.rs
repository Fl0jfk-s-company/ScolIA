//! Socle 42, lot V13 (migration 7420) : un seul référentiel de tiers côté établissement (conception §13.1, tableau §21 « V13 »).
//!
//! L'annuaire des prestataires de voyage (`ent_prestataire`, avec ses adresses vérifiées par un humain) et les fournisseurs de la
//! comptabilité (`ent_cg_fournisseur`, socle 48, CG5) restent chacun maître de ce qui les concerne. Ce module les **relie** :
//!
//! - **rattacher** un prestataire à un fournisseur existant, ou **créer le fournisseur depuis le prestataire** (geste humain, droit
//!   `voyages.argent` ou `fournisseurs.gerer` ; la création exige `fournisseurs.gerer`, qui est celui de la comptabilité) ;
//! - **aucune copie** : la création ne reprend que la raison sociale et le SIREN ; les adresses électroniques vérifiées et le téléphone
//!   restent dans l'annuaire des voyages (la vérité reste unique), les coordonnées bancaires dans la comptabilité ;
//! - **dédoublonnage par SIREN** (et par nom) : deux SIREN différents ne se rattachent jamais ; la création est refusée tant qu'un
//!   fournisseur de même SIREN ou de même nom existe (il faut alors le rattacher) ; un fournisseur ne sert qu'à un prestataire à la fois ;
//! - **historique des commandes** lisible des deux côtés : par prestataire (voyages), et par fournisseur (comptabilité, **lecture
//!   seule**). Les factures fournisseurs relèvent de l'argent (socle 48) et ne sont pas traitées ici.
//! - un détachement garde la trace (ligne datée). Les gestes sont journalisés à l'annuaire (jamais de donnée d'élève). Rien n'est envoyé.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite_achats::CreerFournisseurBody;
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::comptabilite_fournisseurs::normaliser_nom;
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::voyages_prestataires_repo::journal_annuaire;
use crate::voyages_repo::{interdit, refus, tx};

const COMMANDES_MAX: i64 = 200;

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LienFournisseur {
    pub fournisseur_id: Uuid,
    pub numero: String,
    pub raison_sociale: String,
    pub siren: Option<String>,
    pub etat: String,
    /// `rattache` ou `cree`.
    pub origine: String,
    pub lie_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CandidatFournisseur {
    pub fournisseur_id: Uuid,
    pub numero: String,
    pub raison_sociale: String,
    pub siren: Option<String>,
    pub etat: String,
    /// `siren` (même SIREN) ou `nom` (même raison sociale, une fois normalisée).
    pub motif: String,
    /// Déjà relié à un autre prestataire : ne peut pas être rattaché.
    pub deja_lie: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TiersVue {
    pub prestataire_id: Uuid,
    pub lien: Option<LienFournisseur>,
    /// Sans lien : les fournisseurs de la comptabilité qui ressemblent à ce prestataire (même SIREN ou même nom).
    pub candidats: Vec<CandidatFournisseur>,
    /// L'appelant peut rattacher, détacher ou créer (droit `voyages.argent` ou `fournisseurs.gerer`).
    pub peut_gerer: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CommandePrestataireVue {
    pub commande_id: Uuid,
    pub numero: i32,
    pub sortie_id: Uuid,
    pub sortie_reference: String,
    pub sortie_titre: String,
    pub prestataire_id: Uuid,
    pub prestataire: String,
    pub statut: String,
    pub montant_centimes: i64,
    pub debut_commande: DateTime<Utc>,
    pub fin_commande: DateTime<Utc>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct PrestaLigne {
    raison_sociale: String,
    siren: Option<String>,
}

#[derive(Debug, FromRow)]
struct FournLigne {
    raison_sociale: String,
    siren: Option<String>,
    etat: String,
}

impl PgEnt {
    /// Geste de rattachement : `voyages.argent` (côté voyages) ou `fournisseurs.gerer` (côté comptabilité).
    async fn tiers_gere(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        for x in [Action::VoyagesArgent, Action::FournisseursGerer] {
            if self
                .a_action_etablissement(a.etablissement_id, a.user_id, a.role, x)
                .await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn tiers_exiger_gestion(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        if self.tiers_gere(a).await? {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    /// Lecture de l'annuaire et de l'historique : gestion, annuaire (`voyages.prestataires`) ou direction (`voyages.valider`).
    async fn tiers_exiger_lecture(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        let gere = self.tiers_gere(a).await?;
        if gere {
            return Ok(true);
        }
        let droits = self.voyages_droits(a).await?;
        if droits.contains(&Action::VoyagesPrestataires) || droits.contains(&Action::VoyagesValider)
        {
            Ok(false)
        } else {
            Err(interdit())
        }
    }

    /// Le lien d'un prestataire avec un fournisseur de la comptabilité, et, sans lien, les rapprochements possibles.
    pub async fn voyage_prestataire_tiers(
        &self,
        a: &Acteur<'_>,
        prestataire: Uuid,
    ) -> Result<TiersVue, EntDbError> {
        let peut_gerer = self.tiers_exiger_lecture(a).await?;
        let mut t = tx(self, a).await?;
        let p = charger_prestataire(&mut t, a.etablissement_id, prestataire).await?;
        let lien = lien_actif(&mut t, a.etablissement_id, prestataire).await?;
        let candidats = if lien.is_some() {
            Vec::new()
        } else {
            candidats_de(&mut t, a.etablissement_id, &p).await?
        };
        t.commit().await.map_err(db)?;
        Ok(TiersVue {
            prestataire_id: prestataire,
            lien,
            candidats,
            peut_gerer,
        })
    }

    /// Rattache un prestataire à un fournisseur existant de la comptabilité. Aucune donnée n'est copiée.
    pub async fn voyage_prestataire_rattacher(
        &self,
        a: &Acteur<'_>,
        prestataire: Uuid,
        fournisseur: Uuid,
    ) -> Result<TiersVue, EntDbError> {
        self.tiers_exiger_gestion(a).await?;
        let mut t = tx(self, a).await?;
        let p = charger_prestataire_verrou(&mut t, a.etablissement_id, prestataire).await?;
        if lien_actif(&mut t, a.etablissement_id, prestataire)
            .await?
            .is_some()
        {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce prestataire est déjà relié à un fournisseur : détachez-le d'abord.",
            ));
        }
        let f: Option<FournLigne> = sqlx::query_as(
            "SELECT raison_sociale, siren, etat FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(fournisseur)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let f = f.ok_or_else(introuvable)?;
        match f.etat.as_str() {
            "actif" | "bloque" => {}
            "fusionne" => return Err(refus(
                RefusMetier::Conflit,
                "Ce fournisseur a été fusionné dans un autre : rattachez celui qui l'a absorbé.",
            )),
            _ => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ce fournisseur est archivé : il ne reçoit plus de rattachement.",
                ))
            }
        }
        if let (Some(x), Some(y)) = (&p.siren, &f.siren) {
            if x != y {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Les deux fiches portent des SIREN différents : ce ne sont pas le même tiers.",
                ));
            }
        }
        inserer_lien(&mut t, a, prestataire, fournisseur, "rattache").await?;
        journal_annuaire(
            &mut t,
            a,
            "prestataire_rattache",
            &format!(
                "Prestataire rattaché au fournisseur : {}",
                ligne(&f.raison_sociale)
            ),
        )
        .await?;
        let v = vue_apres(&mut t, a, prestataire).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Crée le fournisseur de la comptabilité depuis le prestataire (raison sociale et SIREN seulement), puis relie les deux.
    /// Refusé si un fournisseur de même SIREN ou de même nom existe : il faut alors le rattacher. Droit `fournisseurs.gerer` en plus.
    pub async fn voyage_prestataire_fournisseur_creer(
        &self,
        a: &Acteur<'_>,
        prestataire: Uuid,
    ) -> Result<TiersVue, EntDbError> {
        self.tiers_exiger_gestion(a).await?;
        if !self
            .a_action_etablissement(
                a.etablissement_id,
                a.user_id,
                a.role,
                Action::FournisseursGerer,
            )
            .await?
        {
            return Err(interdit());
        }
        let p = {
            let mut t = tx(self, a).await?;
            let p = charger_prestataire(&mut t, a.etablissement_id, prestataire).await?;
            if lien_actif(&mut t, a.etablissement_id, prestataire)
                .await?
                .is_some()
            {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ce prestataire est déjà relié à un fournisseur.",
                ));
            }
            let doublons = candidats_de(&mut t, a.etablissement_id, &p).await?;
            t.commit().await.map_err(db)?;
            if !doublons.is_empty() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Un fournisseur de même SIREN ou de même nom existe déjà : rattachez ce prestataire à ce fournisseur.",
                ));
            }
            p
        };
        let corps = CreerFournisseurBody {
            raison_sociale: p.raison_sociale.clone(),
            siren: p.siren.clone(),
            ignorer_doublon: false,
            ..Default::default()
        };
        // La comptabilité crée sa fiche dans sa propre transaction (numérotation, tiers, compte collectif) ; le lien suit.
        let d = self
            .cg_creer_fournisseur_a(a.etablissement_id, a.user_id, a.role, &corps, Utc::now())
            .await?;
        let mut t = tx(self, a).await?;
        charger_prestataire_verrou(&mut t, a.etablissement_id, prestataire).await?;
        if lien_actif(&mut t, a.etablissement_id, prestataire)
            .await?
            .is_some()
        {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce prestataire vient d'être relié à un fournisseur.",
            ));
        }
        inserer_lien(&mut t, a, prestataire, d.fournisseur.id, "cree").await?;
        journal_annuaire(
            &mut t,
            a,
            "prestataire_fournisseur_cree",
            &format!(
                "Fournisseur créé depuis le prestataire : {}",
                ligne(&p.raison_sociale)
            ),
        )
        .await?;
        let v = vue_apres(&mut t, a, prestataire).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Détache le prestataire de son fournisseur (la ligne reste, datée). Les commandes passées ne bougent pas.
    pub async fn voyage_prestataire_detacher(
        &self,
        a: &Acteur<'_>,
        prestataire: Uuid,
    ) -> Result<TiersVue, EntDbError> {
        self.tiers_exiger_gestion(a).await?;
        let mut t = tx(self, a).await?;
        charger_prestataire_verrou(&mut t, a.etablissement_id, prestataire).await?;
        let n = sqlx::query(
            "UPDATE ent_prestataire_fournisseur SET delie_le = now(), delie_par_user_id = $3
              WHERE etablissement_id = $1 AND prestataire_id = $2 AND delie_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(prestataire)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journal_annuaire(
            &mut t,
            a,
            "prestataire_detache",
            "Prestataire détaché de son fournisseur",
        )
        .await?;
        let v = vue_apres(&mut t, a, prestataire).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Historique des commandes passées à un prestataire (toutes sorties), les plus récentes d'abord.
    pub async fn voyage_prestataire_commandes(
        &self,
        a: &Acteur<'_>,
        prestataire: Uuid,
    ) -> Result<Vec<CommandePrestataireVue>, EntDbError> {
        self.tiers_exiger_lecture(a).await?;
        let mut t = tx(self, a).await?;
        charger_prestataire(&mut t, a.etablissement_id, prestataire).await?;
        let l = commandes_de(
            &mut t,
            a.etablissement_id,
            "c.prestataire_id = $2",
            prestataire,
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Côté comptabilité, **lecture seule** : les commandes de voyage passées aux prestataires reliés à ce fournisseur.
    pub async fn cg_fournisseur_commandes_voyages_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fournisseur: Uuid,
    ) -> Result<Vec<CommandePrestataireVue>, EntDbError> {
        self.lire_fournisseurs(etab, actor, role).await?;
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(fournisseur)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let l = commandes_de(
            &mut t,
            etab,
            "c.prestataire_id IN (SELECT l.prestataire_id FROM ent_prestataire_fournisseur l
                                   WHERE l.etablissement_id = c.etablissement_id AND l.fournisseur_id = $2 AND l.delie_le IS NULL)",
            fournisseur,
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Côté comptabilité : le prestataire de voyage relié à ce fournisseur, s'il existe (nom seulement : les adresses restent aux voyages).
    pub async fn cg_fournisseur_prestataire_voyages_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fournisseur: Uuid,
    ) -> Result<Option<(Uuid, String)>, EntDbError> {
        self.lire_fournisseurs(etab, actor, role).await?;
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT p.id, p.raison_sociale FROM ent_prestataire_fournisseur l
               JOIN ent_prestataire p ON p.etablissement_id = l.etablissement_id AND p.id = l.prestataire_id
              WHERE l.etablissement_id = $1 AND l.fournisseur_id = $2 AND l.delie_le IS NULL",
        )
        .bind(etab)
        .bind(fournisseur)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }
}

fn ligne(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(160)
        .collect()
}

async fn charger_prestataire(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<PrestaLigne, EntDbError> {
    sqlx::query_as(
        "SELECT raison_sociale, siren FROM ent_prestataire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn charger_prestataire_verrou(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<PrestaLigne, EntDbError> {
    sqlx::query_as("SELECT raison_sociale, siren FROM ent_prestataire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn lien_actif(
    conn: &mut PgConnection,
    etab: Uuid,
    prestataire: Uuid,
) -> Result<Option<LienFournisseur>, EntDbError> {
    sqlx::query_as(
        "SELECT f.id AS fournisseur_id, f.numero, f.raison_sociale, f.siren, f.etat, l.origine, l.lie_le
           FROM ent_prestataire_fournisseur l
           JOIN ent_cg_fournisseur f ON f.etablissement_id = l.etablissement_id AND f.id = l.fournisseur_id
          WHERE l.etablissement_id = $1 AND l.prestataire_id = $2 AND l.delie_le IS NULL",
    )
    .bind(etab)
    .bind(prestataire)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

async fn candidats_de(
    conn: &mut PgConnection,
    etab: Uuid,
    p: &PrestaLigne,
) -> Result<Vec<CandidatFournisseur>, EntDbError> {
    let normalise = normaliser_nom(&p.raison_sociale);
    sqlx::query_as(
        "SELECT f.id AS fournisseur_id, f.numero, f.raison_sociale, f.siren, f.etat,
                CASE WHEN $2::text IS NOT NULL AND f.siren = $2 THEN 'siren' ELSE 'nom' END AS motif,
                EXISTS (SELECT 1 FROM ent_prestataire_fournisseur l
                         WHERE l.etablissement_id = f.etablissement_id AND l.fournisseur_id = f.id AND l.delie_le IS NULL) AS deja_lie
           FROM ent_cg_fournisseur f
          WHERE f.etablissement_id = $1 AND f.etat IN ('actif', 'bloque')
            AND (($2::text IS NOT NULL AND f.siren = $2) OR f.nom_normalise = $3)
          ORDER BY f.numero LIMIT 20",
    )
    .bind(etab)
    .bind(&p.siren)
    .bind(&normalise)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn inserer_lien(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    prestataire: Uuid,
    fournisseur: Uuid,
    origine: &str,
) -> Result<(), EntDbError> {
    let r = sqlx::query(
        "INSERT INTO ent_prestataire_fournisseur (id, etablissement_id, prestataire_id, fournisseur_id, origine, lie_par_user_id)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(a.etablissement_id)
    .bind(prestataire)
    .bind(fournisseur)
    .bind(origine)
    .bind(a.user_id)
    .execute(conn)
    .await;
    if let Err(sqlx::Error::Database(e)) = &r {
        if e.is_unique_violation() {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce prestataire ou ce fournisseur est déjà relié à un autre.",
            ));
        }
    }
    r.map_err(db)?;
    Ok(())
}

async fn vue_apres(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    prestataire: Uuid,
) -> Result<TiersVue, EntDbError> {
    let lien = lien_actif(conn, a.etablissement_id, prestataire).await?;
    Ok(TiersVue {
        prestataire_id: prestataire,
        lien,
        candidats: Vec::new(),
        peut_gerer: true,
    })
}

/// Commandes filtrées par `filtre` (qui référence `c`, `$1` = établissement, `$2` = identifiant), plus récentes d'abord.
async fn commandes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    filtre: &str,
    id: Uuid,
) -> Result<Vec<CommandePrestataireVue>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT c.id AS commande_id, c.numero, c.sortie_id, s.reference AS sortie_reference, s.titre AS sortie_titre,
                c.prestataire_id, p.raison_sociale AS prestataire, c.statut, c.montant_centimes, c.debut_commande, c.fin_commande, c.cree_le
           FROM ent_sortie_commande c
           JOIN ent_sortie s ON s.etablissement_id = c.etablissement_id AND s.id = c.sortie_id
           JOIN ent_prestataire p ON p.etablissement_id = c.etablissement_id AND p.id = c.prestataire_id
          WHERE c.etablissement_id = $1 AND {filtre}
          ORDER BY c.cree_le DESC, c.id LIMIT {COMMANDES_MAX}"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)
}
