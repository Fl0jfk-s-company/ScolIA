//! Socle 17, lot AN7 : traductions et version simple **relues par un humain** (§15), courriers papier (§14.3).
//!
//! * Aucun fournisseur d'IA ni de traduction : le texte est saisi, puis relu ; rien de non relu n'est lisible par
//!   un destinataire. Une traduction vaut pour la version traduite : une correction la rend caduque.
//! * Courriers : responsables **sans accès en ligne** (pas de compte) ou qui demandent le papier, lien communicant et
//!   sollicitable seulement. L'adresse vient de [`PgEnt::adresse_postale_permise`] : une adresse protégée n'est
//!   **jamais** imprimée.
use ent_pdf::{Align, Document, Meta, Police};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use domain_eleve::publication::plan_contenu;

use crate::publications::{charger, introuvable, refus, CONDITION_LIEN};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const ADRESSE_NON_IMPRIMEE: &str = "Adresse non imprimée : à remettre par la direction.";

#[derive(Debug, Clone, Deserialize)]
pub struct SaisieTraduction {
    pub langue: String,
    /// Version simple (facile à lire), en français ou dans une autre langue.
    #[serde(default)]
    pub falc: bool,
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Traduction {
    pub id: Uuid,
    pub langue: String,
    pub falc: bool,
    pub titre: String,
    pub chapeau: Option<String>,
    pub corps: String,
    pub relue: bool,
}

#[derive(Debug, Clone)]
pub struct LotPapier {
    pub pdf: Vec<u8>,
    pub nb_lettres: usize,
    pub nb_adresses_non_imprimees: usize,
}

impl PgEnt {
    /// Enregistre (ou remplace) la traduction de la version courante ; elle redevient « à relire ».
    pub async fn pub_traduction_saisir_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
        s: SaisieTraduction,
    ) -> Result<Uuid, EntDbError> {
        self.pub_visible(etab, user, role, publication).await?;
        let langue = s.langue.trim().to_ascii_lowercase();
        if !(2..=3).contains(&langue.len()) || !langue.chars().all(|c| c.is_ascii_lowercase()) {
            return Err(EntDbError::SaisieInvalide(
                "langue : code de 2 ou 3 lettres",
            ));
        }
        if langue == "fr" && !s.falc {
            return Err(EntDbError::SaisieInvalide(
                "en français, seule la version simple se saisit ici",
            ));
        }
        let (titre, chapeau, corps) =
            plan_contenu(&s.titre, s.chapeau.as_deref(), &s.corps).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, publication, true).await?;
        if matches!(b.statut.as_str(), "retiree" | "expiree" | "archivee") {
            return Err(EntDbError::ConflitDossier("publication close"));
        }
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO ent_pub_traduction (id, etablissement_id, publication_id, version_numero, langue, falc,
                                             titre, chapeau, corps, saisie_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
             ON CONFLICT (etablissement_id, publication_id, version_numero, langue, falc)
             DO UPDATE SET titre = EXCLUDED.titre, chapeau = EXCLUDED.chapeau, corps = EXCLUDED.corps,
                           saisie_par_user_id = EXCLUDED.saisie_par_user_id, relue_par_user_id = NULL,
                           relue_le = NULL, modifie_le = now()
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(publication)
        .bind(b.version)
        .bind(&langue)
        .bind(s.falc)
        .bind(&titre)
        .bind(&chapeau)
        .bind(&corps)
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Geste humain de relecture : à partir de là, les destinataires la lisent.
    pub async fn pub_traduction_relire_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
        traduction: Uuid,
    ) -> Result<(), EntDbError> {
        self.pub_visible(etab, user, role, publication).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_pub_traduction t SET relue_par_user_id = $4, relue_le = now(), modifie_le = now()
               FROM ent_pub_publication p
              WHERE t.etablissement_id = $1 AND t.publication_id = $2 AND t.id = $3
                AND p.etablissement_id = t.etablissement_id AND p.id = t.publication_id
                AND p.version_courante = t.version_numero",
        )
        .bind(etab)
        .bind(publication)
        .bind(traduction)
        .bind(user)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await?;
        Ok(())
    }

    /// Traductions de la version courante : toutes pour l'auteur, les seules relues pour un destinataire.
    pub async fn pub_traductions_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
    ) -> Result<Vec<Traduction>, EntDbError> {
        let auteur = self
            .pub_visible(etab, user, role, publication)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if !auteur {
            let ok: Option<(i32,)> = sqlx::query_as(&format!(
                "SELECT 1 FROM ent_pub_destinataire d
                   JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                                             AND p.statut = 'publiee' AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
                  WHERE d.etablissement_id = $1 AND d.user_id = $2 AND d.publication_id = $4 AND d.retire_le IS NULL
                    AND {CONDITION_LIEN} LIMIT 1"
            ))
            .bind(etab)
            .bind(user)
            .bind(role)
            .bind(publication)
            .fetch_optional(&mut *tx)
            .await?;
            ok.ok_or_else(introuvable)?;
        }
        let lignes = sqlx::query_as(
            "SELECT t.id, t.langue, t.falc, t.titre, t.chapeau, t.corps, t.relue_le IS NOT NULL AS relue
               FROM ent_pub_traduction t
               JOIN ent_pub_publication p ON p.etablissement_id = t.etablissement_id AND p.id = t.publication_id
                                         AND p.version_courante = t.version_numero
              WHERE t.etablissement_id = $1 AND t.publication_id = $2 AND ($3 OR t.relue_le IS NOT NULL)
              ORDER BY t.langue, t.falc",
        )
        .bind(etab)
        .bind(publication)
        .bind(auteur)
        .fetch_all(&mut *tx)
        .await?;
        Ok(lignes)
    }

    /// Lot de courriers d'une publication **publiée** aux familles sans accès en ligne.
    pub async fn pub_courriers_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
    ) -> Result<LotPapier, EntDbError> {
        // Publier : les courriers portent des noms et des adresses ; l'auteur limité ne sort que les siennes.
        self.limite_publieur(etab, user, role).await?;
        let (p, limite) = self.pub_visible(etab, user, role, publication).await?;
        if p.statut != "publiee" || p.public_vise == "personnels" {
            return Err(EntDbError::ConflitDossier(
                "seule une publication publiée aux familles s'imprime",
            ));
        }
        // Audience au consentement, suspension possible : jamais de lot papier pour les représentants.
        if p.nature == "representants" {
            return Err(EntDbError::ConflitDossier(
                "une publication de représentants ne s'imprime pas ici",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Les élèves de l'audience figée à la publication, bornés à la portée actuelle de l'auteur.
        let eleves: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT eleve_id FROM ent_pub_destinataire
              WHERE etablissement_id = $1 AND publication_id = $2 AND retire_le IS NULL AND eleve_id IS NOT NULL",
        )
        .bind(etab)
        .bind(publication)
        .fetch_all(&mut *tx)
        .await?;
        let mut ids: std::collections::BTreeSet<Uuid> = eleves.into_iter().map(|(e,)| e).collect();
        // Les élèves dont aucun responsable n'a de compte ne sont pas dans les destinataires : les critères les ajoutent.
        let public = domain_eleve::publication::PublicVise::parse(&p.public_vise)
            .ok_or(EntDbError::ConflitDossier("public inconnu"))?;
        let (audience, _) = self
            .calculer_audience_pub(etab, &limite, publication, public, &mut tx)
            .await?;
        ids.extend(audience.eleves);
        if let Some(permis) = &limite {
            ids.retain(|e| permis.contains(e));
        }
        let ids: Vec<Uuid> = ids.into_iter().collect();
        let familles: Vec<(Uuid, String, Option<String>, String, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT per.id, per.nom, per.prenom, e.nom, e.prenom
               FROM ent_eleve_lien_annonces_sollicitable l
               JOIN ent_personne per ON per.etablissement_id = l.etablissement_id AND per.id = l.personne_id
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
               LEFT JOIN ent_personne_preference pref
                      ON pref.etablissement_id = l.etablissement_id AND pref.personne_id = l.personne_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = ANY($2) AND l.autorite_parentale
                AND (l.user_id IS NULL OR COALESCE(pref.courrier_papier, false))
              ORDER BY e.nom, e.prenom, per.nom, per.id",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await?;
        drop(tx);

        let mut doc = Document::new(Meta {
            titre: p.titre.clone(),
            auteur: "Établissement".to_string(),
            creation: None,
        });
        let mut masquees = 0usize;
        for (i, (personne, nom, prenom, eleve_nom, eleve_prenom)) in familles.iter().enumerate() {
            if i > 0 {
                doc.saut_de_page();
            }
            doc.texte(
                &format!("{} {}", prenom.as_deref().unwrap_or(""), nom),
                Police::Helvetica,
                11.0,
                Align::Droite,
            );
            match self.adresse_postale_permise(etab, *personne).await? {
                Some(adresse) => doc.texte(&adresse, Police::Helvetica, 11.0, Align::Droite),
                None => {
                    masquees += 1;
                    doc.texte(ADRESSE_NON_IMPRIMEE, Police::Helvetica, 9.0, Align::Droite);
                }
            }
            doc.espace(24.0);
            doc.paragraphe(&format!(
                "Concerne : {} {}",
                eleve_prenom.as_deref().unwrap_or(""),
                eleve_nom
            ));
            doc.titre(&p.titre);
            if let Some(c) = &p.chapeau {
                doc.paragraphe(c);
            }
            doc.paragraphe(&p.corps);
        }
        if familles.is_empty() {
            doc.paragraphe("Aucune famille à informer sur papier pour cette publication.");
        }
        let pdf = doc.octets();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_pub_lot_papier (id, etablissement_id, publication_id, genere_par_user_id, nb_lettres,
                                             nb_adresses_non_imprimees)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(publication)
        .bind(user)
        .bind(familles.len() as i32)
        .bind(masquees as i32)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(LotPapier {
            pdf,
            nb_lettres: familles.len(),
            nb_adresses_non_imprimees: masquees,
        })
    }
}
