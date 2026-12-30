//! Certificats de parcours : parcours de l'établissement, élèves inscrits, lignes rédigées par l'équipe, signature
//! des professeurs puis validation par la direction, qui émet le certificat (numéro, code de vérification, coffre).
//!
//! Droits : tout membre du personnel qui trouve un élève peut créer un parcours ; seuls l'équipe du parcours
//! (créateur et collaborateurs) et la direction le voient et le tiennent. Un professeur n'inscrit que ses élèves.
//! Un signataire désigné voit et signe ce qu'on lui demande. Les lignes ne changent plus dès l'envoi à la signature.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents::{DonneeRendu, CERTIFICAT_PARCOURS};
use crate::documents_natures::{
    titulaires_destinataires, CLE_NAISSANCE, CLE_NOM, CLE_PARCOURS, CLE_PRENOM, PREFIXE_LIGNE,
    PREFIXE_SIGNATAIRE, VUE_DOCUMENTS,
};
use crate::documents_repo::{DemandeEmission, DestinataireDoc, Moteur, SujetDoc};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};

/// Un certificat tient sur une page ou deux : au-delà, ce n'est plus un certificat.
pub const LIGNES_MAX: usize = 30;
pub const SIGNATAIRES_MAX: usize = 12;
pub const LOT_MAX: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct Parcours {
    pub id: Uuid,
    pub nom: String,
    pub description: String,
    pub actif: bool,
    pub eleves: i64,
    pub emis: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ligne {
    pub id: Uuid,
    pub titre: String,
    pub periode: String,
    pub description: String,
    pub auteur: String,
    pub de_moi: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Signataire {
    pub user_id: Uuid,
    pub nom: String,
    pub a_signe: bool,
    pub moi: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Attribution {
    pub id: Uuid,
    pub parcours_id: Uuid,
    pub parcours: String,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub classe: Option<String>,
    pub statut: String,
    pub motif_retour: Option<String>,
    pub lignes: Vec<Ligne>,
    pub signataires: Vec<Signataire>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NouvelleLigne {
    pub titre: String,
    #[serde(default)]
    pub periode: String,
    #[serde(default)]
    pub description: String,
}

/// Ce qu'un traitement par lot a fait : `ignores` = pas dans le bon état, ou pas pour cette personne.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Bilan {
    pub faits: usize,
    pub ignores: usize,
}

fn refuse(msg: &'static str) -> EntDbError {
    EntDbError::Refus(crate::service::RefusMetier::Invalide, msg)
}

fn borne(s: &str, min: usize, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let s = s.trim();
    if (min..=max).contains(&s.chars().count()) {
        Ok(s.to_string())
    } else {
        Err(refuse(msg))
    }
}

fn lot(ids: &[Uuid]) -> Result<BTreeSet<Uuid>, EntDbError> {
    if ids.is_empty() || ids.len() > LOT_MAX {
        return Err(refuse("choisissez entre 1 et 200 élèves"));
    }
    Ok(ids.iter().copied().collect())
}

impl PgEnt {
    async fn parcours_personnel(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        let staff = ent_auth::Role::parse(a.role).is_some_and(|r| r.is_staff());
        if staff
            && self
                .a_action_etablissement(
                    a.etablissement_id,
                    a.user_id,
                    a.role,
                    Action::ElevesAnnuaire,
                )
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Direction et secrétariat : voient tout, valident et émettent.
    pub async fn parcours_est_gestionnaire(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        let staff = ent_auth::Role::parse(a.role).is_some_and(|r| r.is_staff());
        Ok(staff
            && self
                .a_action_etablissement(
                    a.etablissement_id,
                    a.user_id,
                    a.role,
                    Action::DocumentsEmettre,
                )
                .await?)
    }

    async fn parcours_tx<'s>(&'s self, a: &Acteur<'_>) -> Result<TenantTx<'s>, EntDbError> {
        TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)
    }

    /// Équipe du parcours ou direction ; un parcours d'un autre établissement est introuvable.
    async fn parcours_exiger_equipe(
        &self,
        a: &Acteur<'_>,
        parcours: Uuid,
    ) -> Result<(), EntDbError> {
        self.parcours_personnel(a).await?;
        let mut tx = self.parcours_tx(a).await?;
        let dans_equipe: Option<bool> = sqlx::query_scalar(
            "SELECT p.cree_par = $3 OR EXISTS (SELECT 1 FROM ent_parcours_collaborateur c
                     WHERE c.etablissement_id = p.etablissement_id AND c.parcours_id = p.id AND c.user_id = $3)
               FROM ent_parcours p WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(a.etablissement_id)
        .bind(parcours)
        .bind(a.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match dans_equipe {
            None => Err(introuvable()),
            Some(true) => Ok(()),
            Some(false) if self.parcours_est_gestionnaire(a).await? => Ok(()),
            Some(false) => Err(EntDbError::Forbidden),
        }
    }

    pub async fn parcours_creer(
        &self,
        a: &Acteur<'_>,
        nom: &str,
        description: &str,
    ) -> Result<Uuid, EntDbError> {
        self.parcours_personnel(a).await?;
        let nom = borne(nom, 2, 120, "nom du parcours : 2 à 120 caractères")?;
        let description = borne(description, 0, 600, "description trop longue")?;
        let id = Uuid::new_v4();
        let mut tx = self.parcours_tx(a).await?;
        sqlx::query(
            "INSERT INTO ent_parcours (etablissement_id, id, nom, description, cree_par) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(nom)
        .bind(description)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les parcours que la personne tient (tous pour la direction).
    pub async fn parcours_lister(&self, a: &Acteur<'_>) -> Result<Vec<Parcours>, EntDbError> {
        self.parcours_personnel(a).await?;
        let tous = self.parcours_est_gestionnaire(a).await?;
        let mut tx = self.parcours_tx(a).await?;
        let lignes: Vec<(Uuid, String, String, bool, i64, i64)> = sqlx::query_as(
            "SELECT p.id, p.nom, p.description, p.actif,
                    count(t.id), count(t.id) FILTER (WHERE t.statut = 'emis')
               FROM ent_parcours p
               LEFT JOIN ent_parcours_attribution t
                 ON t.etablissement_id = p.etablissement_id AND t.parcours_id = p.id
              WHERE p.etablissement_id = $1 AND ($3 OR p.cree_par = $2 OR EXISTS (
                    SELECT 1 FROM ent_parcours_collaborateur c
                     WHERE c.etablissement_id = p.etablissement_id AND c.parcours_id = p.id AND c.user_id = $2))
              GROUP BY p.id, p.nom, p.description, p.actif
              ORDER BY p.actif DESC, p.nom",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(tous)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(id, nom, description, actif, eleves, emis)| Parcours {
                id,
                nom,
                description,
                actif,
                eleves,
                emis,
            })
            .collect())
    }

    /// Ajoute un collègue (personnel du même établissement) à l'équipe.
    pub async fn parcours_ajouter_collaborateur(
        &self,
        a: &Acteur<'_>,
        parcours: Uuid,
        user: Uuid,
    ) -> Result<(), EntDbError> {
        self.parcours_exiger_equipe(a, parcours).await?;
        let mut tx = self.parcours_tx(a).await?;
        exiger_agent(&mut tx, a.etablissement_id, user).await?;
        sqlx::query(
            "INSERT INTO ent_parcours_collaborateur (etablissement_id, parcours_id, user_id)
             VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
        )
        .bind(a.etablissement_id)
        .bind(parcours)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Inscrit une classe et/ou des élèves désignés ; un professeur n'inscrit que les siens. Rejouable.
    pub async fn parcours_inscrire(
        &self,
        a: &Acteur<'_>,
        parcours: Uuid,
        classe: Option<&str>,
        eleves: &[Uuid],
    ) -> Result<Bilan, EntDbError> {
        self.parcours_exiger_equipe(a, parcours).await?;
        if eleves.len() > LOT_MAX {
            return Err(refuse("200 élèves au plus à la fois"));
        }
        let mut ids: BTreeSet<Uuid> = BTreeSet::new();
        for e in eleves {
            self.exiger_perimetre_prof(a.etablissement_id, a.user_id, a.role, *e)
                .await?;
            // Élève protégé : introuvable pour un tiers, sinon l'inscrire le révélerait.
            self.exiger_eleve_visible(a.etablissement_id, a.user_id, a.role, *e)
                .await?;
            ids.insert(*e);
        }
        if let Some(c) = classe.map(str::trim).filter(|c| !c.is_empty()) {
            let jour = self.aujourdhui_etablissement(a.etablissement_id).await?;
            let liste = self
                .list_trombi_classe_for_actor(a.etablissement_id, a.user_id, a.role, c, jour)
                .await?;
            ids.extend(liste.into_iter().map(|e| e.eleve_id));
        }
        if ids.is_empty() {
            return Err(refuse("aucun élève à inscrire"));
        }
        let mut tx = self.parcours_tx(a).await?;
        let mut bilan = Bilan::default();
        for e in ids {
            let n = sqlx::query(
                "INSERT INTO ent_parcours_attribution (etablissement_id, id, parcours_id, eleve_id)
                 SELECT $1, $2, $3, id FROM ent_eleve WHERE etablissement_id = $1 AND id = $4
                 ON CONFLICT (etablissement_id, parcours_id, eleve_id) DO NOTHING",
            )
            .bind(a.etablissement_id)
            .bind(Uuid::new_v4())
            .bind(parcours)
            .bind(e)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 1 {
                bilan.faits += 1;
            } else {
                bilan.ignores += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Retire un élève tant que rien n'est parti à la signature.
    pub async fn parcours_desinscrire(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
    ) -> Result<(), EntDbError> {
        let parcours = self.parcours_de(a, attribution).await?;
        self.parcours_exiger_equipe(a, parcours).await?;
        let mut tx = self.parcours_tx(a).await?;
        let n = sqlx::query(
            "DELETE FROM ent_parcours_attribution
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'brouillon'",
        )
        .bind(a.etablissement_id)
        .bind(attribution)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refuse("le certificat est déjà parti à la signature"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn parcours_de(&self, a: &Acteur<'_>, attribution: Uuid) -> Result<Uuid, EntDbError> {
        self.parcours_personnel(a).await?;
        let mut tx = self.parcours_tx(a).await?;
        sqlx::query_scalar(
            "SELECT parcours_id FROM ent_parcours_attribution WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(attribution)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    /// La même ligne sur un ou plusieurs certificats encore en brouillon.
    pub async fn parcours_ajouter_ligne(
        &self,
        a: &Acteur<'_>,
        attributions: &[Uuid],
        ligne: &NouvelleLigne,
    ) -> Result<Bilan, EntDbError> {
        let titre = borne(
            &ligne.titre,
            2,
            120,
            "titre de la ligne : 2 à 120 caractères",
        )?;
        let periode = borne(&ligne.periode, 0, 80, "période trop longue")?;
        let description = borne(&ligne.description, 0, 600, "description trop longue")?;
        let ids = lot(attributions)?;
        let mut equipes = BTreeSet::new();
        for id in &ids {
            equipes.insert(self.parcours_de(a, *id).await?);
        }
        for p in equipes {
            self.parcours_exiger_equipe(a, p).await?;
        }
        let mut tx = self.parcours_tx(a).await?;
        let mut bilan = Bilan::default();
        for id in ids {
            let n = sqlx::query(
                "INSERT INTO ent_parcours_ligne (etablissement_id, id, attribution_id, titre, periode, description, auteur)
                 SELECT $1, $2, t.id, $4, $5, $6, $7 FROM ent_parcours_attribution t
                  WHERE t.etablissement_id = $1 AND t.id = $3 AND t.statut = 'brouillon'
                    AND (SELECT count(*) FROM ent_parcours_ligne l
                          WHERE l.etablissement_id = $1 AND l.attribution_id = $3) < $8
                  FOR UPDATE OF t",
            )
            .bind(a.etablissement_id)
            .bind(Uuid::new_v4())
            .bind(id)
            .bind(&titre)
            .bind(&periode)
            .bind(&description)
            .bind(a.user_id)
            .bind(LIGNES_MAX as i64)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 1 {
                bilan.faits += 1;
            } else {
                bilan.ignores += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Chacun retire ses propres lignes ; la direction, toutes. Brouillon seulement.
    pub async fn parcours_retirer_ligne(
        &self,
        a: &Acteur<'_>,
        ligne: Uuid,
    ) -> Result<(), EntDbError> {
        self.parcours_personnel(a).await?;
        let tout = self.parcours_est_gestionnaire(a).await?;
        let mut tx = self.parcours_tx(a).await?;
        let n = sqlx::query(
            "DELETE FROM ent_parcours_ligne l USING ent_parcours_attribution t
              WHERE l.etablissement_id = $1 AND l.id = $2 AND ($4 OR l.auteur = $3)
                AND t.etablissement_id = l.etablissement_id AND t.id = l.attribution_id AND t.statut = 'brouillon'",
        )
        .bind(a.etablissement_id)
        .bind(ligne)
        .bind(a.user_id)
        .bind(tout)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Forbidden);
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Envoie à la signature. Sans liste, les signataires sont les auteurs des lignes. Les lignes sont figées.
    pub async fn parcours_soumettre(
        &self,
        a: &Acteur<'_>,
        attributions: &[Uuid],
        signataires: &[Uuid],
    ) -> Result<Bilan, EntDbError> {
        let ids = lot(attributions)?;
        if signataires.len() > SIGNATAIRES_MAX {
            return Err(refuse("12 signataires au plus"));
        }
        let mut equipes = BTreeSet::new();
        for id in &ids {
            equipes.insert(self.parcours_de(a, *id).await?);
        }
        for p in equipes {
            self.parcours_exiger_equipe(a, p).await?;
        }
        let mut tx = self.parcours_tx(a).await?;
        for u in signataires {
            exiger_agent(&mut tx, a.etablissement_id, *u).await?;
        }
        let mut bilan = Bilan::default();
        for id in ids {
            let auteurs: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT l.auteur FROM ent_parcours_ligne l
                   JOIN ent_parcours_attribution t ON t.etablissement_id = l.etablissement_id AND t.id = l.attribution_id
                  WHERE l.etablissement_id = $1 AND l.attribution_id = $2 AND t.statut = 'brouillon'",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            // Sans ligne (ou hors brouillon) : rien à certifier.
            if auteurs.is_empty() {
                bilan.ignores += 1;
                continue;
            }
            let qui: BTreeSet<Uuid> = if signataires.is_empty() {
                auteurs.into_iter().take(SIGNATAIRES_MAX).collect()
            } else {
                signataires.iter().copied().collect()
            };
            sqlx::query(
                "UPDATE ent_parcours_attribution SET statut = 'a_signer', motif_retour = NULL
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'brouillon'",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for u in qui {
                sqlx::query(
                    "INSERT INTO ent_parcours_signataire (etablissement_id, attribution_id, user_id) VALUES ($1,$2,$3)",
                )
                .bind(a.etablissement_id)
                .bind(id)
                .bind(u)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            bilan.faits += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Signature du professeur désigné, à l'unité ou en lot. La dernière signature passe le certificat à la direction.
    pub async fn parcours_signer(
        &self,
        a: &Acteur<'_>,
        attributions: &[Uuid],
    ) -> Result<Bilan, EntDbError> {
        self.parcours_personnel(a).await?;
        let ids = lot(attributions)?;
        let mut tx = self.parcours_tx(a).await?;
        let mut bilan = Bilan::default();
        for id in ids {
            // Verrou sur le certificat : deux dernières signatures simultanées ne se manquent pas.
            sqlx::query("SELECT 1 FROM ent_parcours_attribution WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(a.etablissement_id)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let n = sqlx::query(
                "UPDATE ent_parcours_signataire s SET signe_le = now()
                  FROM ent_parcours_attribution t
                 WHERE s.etablissement_id = $1 AND s.attribution_id = $2 AND s.user_id = $3 AND s.signe_le IS NULL
                   AND t.etablissement_id = s.etablissement_id AND t.id = s.attribution_id AND t.statut = 'a_signer'",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                bilan.ignores += 1;
                continue;
            }
            sqlx::query(
                "UPDATE ent_parcours_attribution SET statut = 'a_valider'
                  WHERE etablissement_id = $1 AND id = $2 AND NOT EXISTS (
                        SELECT 1 FROM ent_parcours_signataire s
                         WHERE s.etablissement_id = $1 AND s.attribution_id = $2 AND s.signe_le IS NULL)",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            bilan.faits += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Renvoie en brouillon (direction ou signataire), avec un motif ; les signatures sont à refaire.
    pub async fn parcours_retourner(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.parcours_personnel(a).await?;
        let motif = borne(motif, 3, 500, "indiquez le motif (3 à 500 caractères)")?;
        let direction = self.parcours_est_gestionnaire(a).await?;
        let mut tx = self.parcours_tx(a).await?;
        let n = sqlx::query(
            "UPDATE ent_parcours_attribution t SET statut = 'brouillon', motif_retour = $3
              WHERE t.etablissement_id = $1 AND t.id = $2 AND t.statut IN ('a_signer', 'a_valider')
                AND ($4 OR EXISTS (SELECT 1 FROM ent_parcours_signataire s
                      WHERE s.etablissement_id = $1 AND s.attribution_id = $2 AND s.user_id = $5))",
        )
        .bind(a.etablissement_id)
        .bind(attribution)
        .bind(&motif)
        .bind(direction)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("DELETE FROM ent_parcours_signataire WHERE etablissement_id = $1 AND attribution_id = $2")
            .bind(a.etablissement_id)
            .bind(attribution)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Certificats que la personne peut voir : ceux de ses parcours (tous pour la direction) et ceux qu'elle signe.
    pub async fn parcours_attributions(
        &self,
        a: &Acteur<'_>,
        parcours: Option<Uuid>,
    ) -> Result<Vec<Attribution>, EntDbError> {
        self.parcours_personnel(a).await?;
        let tous = self.parcours_est_gestionnaire(a).await?;
        let mut tx = self.parcours_tx(a).await?;
        type L = (
            Uuid,
            Uuid,
            String,
            Uuid,
            String,
            String,
            Option<String>,
            String,
            Option<String>,
        );
        // Sans parcours désigné : « à traiter » (à signer par moi, ou à valider pour la direction).
        let lignes: Vec<L> = sqlx::query_as(
            "SELECT t.id, p.id, p.nom, e.id, e.nom, e.prenom, e.classe, t.statut, t.motif_retour
               FROM ent_parcours_attribution t
               JOIN ent_parcours p ON p.etablissement_id = t.etablissement_id AND p.id = t.parcours_id
               JOIN ent_eleve e ON e.etablissement_id = t.etablissement_id AND e.id = t.eleve_id
              WHERE t.etablissement_id = $1
                AND CASE WHEN $4::uuid IS NULL THEN
                      (t.statut = 'a_signer' AND EXISTS (SELECT 1 FROM ent_parcours_signataire s
                          WHERE s.etablissement_id = $1 AND s.attribution_id = t.id AND s.user_id = $2
                            AND s.signe_le IS NULL))
                      OR ($3 AND t.statut = 'a_valider')
                    ELSE p.id = $4 AND ($3 OR p.cree_par = $2 OR EXISTS (
                          SELECT 1 FROM ent_parcours_collaborateur c
                           WHERE c.etablissement_id = $1 AND c.parcours_id = p.id AND c.user_id = $2))
                    END
              ORDER BY e.classe, e.nom, e.prenom
              LIMIT 1000",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(tous)
        .bind(parcours)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut lignes = lignes;
        // Élèves protégés : retirés pour un tiers, même membre de l'équipe du parcours.
        self.retirer_eleves_caches(a.etablissement_id, a.user_id, a.role, &mut lignes, |l| l.3)
            .await?;
        let mut out = Vec::with_capacity(lignes.len());
        for (id, parcours_id, parcours, eleve_id, nom, prenom, classe, statut, motif_retour) in
            lignes
        {
            out.push(Attribution {
                id,
                parcours_id,
                parcours,
                eleve_id,
                eleve: format!("{} {prenom}", nom.to_uppercase()),
                classe,
                statut,
                motif_retour,
                lignes: lignes_de(&mut tx, a, id).await?,
                signataires: signataires_de(&mut tx, a, id).await?,
            });
        }
        Ok(out)
    }

    /// La direction valide : le certificat est émis (document numéroté, vérifiable, remis à la famille).
    pub async fn parcours_valider(
        &self,
        a: &Acteur<'_>,
        attributions: &[Uuid],
        moteur: &Moteur<'_>,
    ) -> Result<Bilan, EntDbError> {
        if !self.parcours_est_gestionnaire(a).await? {
            return Err(EntDbError::Forbidden);
        }
        let ids = lot(attributions)?;
        let mut bilan = Bilan::default();
        for id in ids {
            // La place est prise avant l'émission : deux validations simultanées n'émettent qu'un certificat.
            let mut tx = self.parcours_tx(a).await?;
            let pris: Option<(Uuid, String)> = sqlx::query_as(
                "UPDATE ent_parcours_attribution t SET statut = 'emis', emis_le = now()
                   FROM ent_parcours p
                  WHERE t.etablissement_id = $1 AND t.id = $2 AND t.statut = 'a_valider'
                    AND p.etablissement_id = t.etablissement_id AND p.id = t.parcours_id
                  RETURNING t.eleve_id, p.nom",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            let Some((eleve, parcours)) = pris else {
                bilan.ignores += 1;
                continue;
            };
            match self.parcours_emettre(a, id, eleve, &parcours, moteur).await {
                Ok(document) => {
                    let mut tx = self.parcours_tx(a).await?;
                    sqlx::query(
                        "UPDATE ent_parcours_attribution SET document_id = $3 WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(a.etablissement_id)
                    .bind(id)
                    .bind(document)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    tx.commit().await.map_err(db)?;
                    bilan.faits += 1;
                }
                Err(e) => {
                    let mut tx = self.parcours_tx(a).await?;
                    sqlx::query(
                        "UPDATE ent_parcours_attribution SET statut = 'a_valider', emis_le = NULL
                          WHERE etablissement_id = $1 AND id = $2 AND document_id IS NULL",
                    )
                    .bind(a.etablissement_id)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    tx.commit().await.map_err(db)?;
                    return Err(e);
                }
            }
        }
        Ok(bilan)
    }

    async fn parcours_emettre(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
        eleve: Uuid,
        parcours: &str,
        moteur: &Moteur<'_>,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = self.parcours_tx(a).await?;
        let (nom, prenom, naissance, jour): (String, String, Option<NaiveDate>, NaiveDate) =
            sqlx::query_as(
                "SELECT nom, prenom, date_naissance, ent_aujourdhui_etab($1) FROM ent_eleve
              WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(eleve)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let naissance = naissance.ok_or_else(|| refuse("date de naissance de l'élève absente"))?;
        let donnee = |cle: String, valeur: String| DonneeRendu { cle, valeur };
        let mut donnees = vec![
            donnee(CLE_NOM.into(), nom.clone()),
            donnee(CLE_PRENOM.into(), prenom.clone()),
            donnee(
                CLE_NAISSANCE.into(),
                naissance.format("%Y-%m-%d").to_string(),
            ),
            donnee(CLE_PARCOURS.into(), parcours.to_string()),
        ];
        for (i, l) in lignes_de(&mut tx, a, attribution)
            .await?
            .into_iter()
            .enumerate()
        {
            let mut texte = l.titre;
            if !l.periode.is_empty() {
                texte = format!("{texte} ({})", l.periode);
            }
            if !l.description.is_empty() {
                texte = format!("{texte} : {}", l.description);
            }
            donnees.push(donnee(format!("{PREFIXE_LIGNE}{i:02}"), texte));
        }
        for (i, s) in signataires_de(&mut tx, a, attribution)
            .await?
            .into_iter()
            .enumerate()
        {
            donnees.push(donnee(format!("{PREFIXE_SIGNATAIRE}{i:02}"), s.nom));
        }
        // Élève majeur : son propre exemplaire ; sinon les titulaires de l'autorité parentale.
        let majeur =
            crate::eleve_photo::majeur_ou_emancipe_tx(&mut tx, a.etablissement_id, eleve, jour)
                .await?;
        let destinataires: Vec<DestinataireDoc> = if majeur {
            let p: Option<(Uuid, bool)> = sqlx::query_as(
                "SELECT id, user_id IS NOT NULL FROM ent_personne
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND fusionnee_dans IS NULL",
            )
            .bind(a.etablissement_id)
            .bind(eleve)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            p.map(|(personne, compte)| DestinataireDoc {
                personne_id: Some(personne),
                agent_id: None,
                nom: Some(format!("{prenom} {nom}")),
                adresse: None,
                au_coffre: compte,
            })
            .into_iter()
            .collect()
        } else {
            titulaires_destinataires(&mut tx, a.etablissement_id, eleve, jour, VUE_DOCUMENTS)
                .await?
        };
        tx.commit().await.map_err(db)?;
        let emis = self
            .emettre_document_for_actor(
                a,
                DemandeEmission {
                    nature_code: CERTIFICAT_PARCOURS.code.to_string(),
                    sujet: SujetDoc::Eleve(eleve),
                    titre: format!(
                        "{} — {parcours} — {prenom} {nom}",
                        CERTIFICAT_PARCOURS.libelle
                    )
                    .chars()
                    .take(200)
                    .collect(),
                    annee_scolaire_id: None,
                    donnees,
                    destinataires,
                    source: Some(("parcours".into(), "attribution".into(), attribution)),
                    au_nom_de_agent_id: None,
                    langue: "fr".to_string(),
                },
                moteur,
            )
            .await?;
        Ok(emis.document_id)
    }

    /// Supprime un parcours sans certificat émis ; sinon il est seulement fermé (les certificats restent valables).
    pub async fn parcours_supprimer(
        &self,
        a: &Acteur<'_>,
        parcours: Uuid,
    ) -> Result<bool, EntDbError> {
        self.parcours_exiger_equipe(a, parcours).await?;
        if !self.parcours_est_gestionnaire(a).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = self.parcours_tx(a).await?;
        let supprime = sqlx::query(
            "DELETE FROM ent_parcours p WHERE p.etablissement_id = $1 AND p.id = $2 AND NOT EXISTS (
                    SELECT 1 FROM ent_parcours_attribution t
                     WHERE t.etablissement_id = $1 AND t.parcours_id = $2 AND t.statut = 'emis')",
        )
        .bind(a.etablissement_id)
        .bind(parcours)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected()
            == 1;
        if !supprime {
            sqlx::query(
                "UPDATE ent_parcours SET actif = FALSE WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(parcours)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(supprime)
    }
}

/// Un collègue désigné doit être un membre du personnel de cet établissement.
async fn exiger_agent(conn: &mut PgConnection, etab: Uuid, user: Uuid) -> Result<(), EntDbError> {
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_agent a
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2)",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if existe {
        Ok(())
    } else {
        Err(refuse("ce collègue n'est pas un agent de l'établissement"))
    }
}

async fn lignes_de(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    attribution: Uuid,
) -> Result<Vec<Ligne>, EntDbError> {
    let l: Vec<(Uuid, String, String, String, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT l.id, l.titre, l.periode, l.description, COALESCE(NULLIF(btrim(u.display_name), ''),
                        (SELECT concat_ws(' ', p.prenom, p.nom) FROM ent_personne p
                          WHERE p.etablissement_id = $1 AND p.user_id = u.id LIMIT 1),
                        'Membre du personnel'), l.auteur
           FROM ent_parcours_ligne l LEFT JOIN ent_user u ON u.id = l.auteur
          WHERE l.etablissement_id = $1 AND l.attribution_id = $2 ORDER BY l.cree_le, l.id",
    )
    .bind(a.etablissement_id)
    .bind(attribution)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, titre, periode, description, auteur, qui)| Ligne {
            id,
            titre,
            periode,
            description,
            auteur: auteur.unwrap_or_default(),
            de_moi: qui == a.user_id,
        })
        .collect())
}

async fn signataires_de(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    attribution: Uuid,
) -> Result<Vec<Signataire>, EntDbError> {
    let s: Vec<(Uuid, Option<String>, bool)> = sqlx::query_as(
        "SELECT s.user_id, COALESCE(NULLIF(btrim(u.display_name), ''),
                        (SELECT concat_ws(' ', p.prenom, p.nom) FROM ent_personne p
                          WHERE p.etablissement_id = $1 AND p.user_id = u.id LIMIT 1),
                        'Membre du personnel'), s.signe_le IS NOT NULL
           FROM ent_parcours_signataire s LEFT JOIN ent_user u ON u.id = s.user_id
          WHERE s.etablissement_id = $1 AND s.attribution_id = $2 ORDER BY u.display_name, s.user_id",
    )
    .bind(a.etablissement_id)
    .bind(attribution)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(s.into_iter()
        .map(|(user_id, nom, a_signe)| Signataire {
            user_id,
            nom: nom.unwrap_or_default(),
            a_signe,
            moi: user_id == a.user_id,
        })
        .collect())
}
