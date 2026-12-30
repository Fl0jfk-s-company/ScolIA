//! Socle 47 (pilotage), lot PI2 : tableaux de bord par profil (modèles de tuiles Bento), épingles personnelles et journal des consultations
//! de tableau (`docs/socles/47_PILOTAGE.md` §10, §27.4 ; R-PI1, R-PI7, R-PI26, R-PI31).
//!
//! Une tuile désigne un indicateur du catalogue ; ses valeurs viennent **uniquement** de la porte unique `pilotage_valeur` (secret statistique
//! déjà appliqué). Une tuile sans valeur (indicateur masqué, introuvable ou pas encore calculé) est rendue « indisponible », jamais à zéro.

use crate::internat_nuit::{db, refus};
use crate::pilotage_pi1::IndicateurCatalogue;
use crate::pilotage_pi3::ValeurDiffusee;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::pilotage::{
    composition_valide, modele_par_defaut, profil_tableau_valide, profils_permis, EPINGLES_MAX,
};
use ent_auth::Action;
use uuid::Uuid;

/// Une tuile du tableau : libellé et largeur, plus les valeurs diffusables quand il y en a.
#[derive(Debug, Clone)]
pub struct Tuile {
    pub code: String,
    pub libelle: String,
    pub largeur: i16,
    /// `true` si la tuile vient des épingles de la personne (et non du modèle du profil).
    pub epinglee: bool,
    /// `None` : indisponible (indicateur masqué, absent du catalogue ou pas encore calculé), jamais un zéro (R-PI26).
    pub valeurs: Option<Vec<ValeurDiffusee>>,
}

#[derive(Debug, Clone)]
pub struct Tableau {
    pub profil: String,
    /// `true` si le modèle est celui de l'établissement, `false` s'il s'agit du modèle par défaut.
    pub modele_etablissement: bool,
    pub tuiles: Vec<Tuile>,
}

impl PgEnt {
    async fn pilotage_modele_lire(
        &self,
        etab: Uuid,
        profil: &str,
    ) -> Result<Option<Vec<(String, i16)>>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM pil_tableau_modele WHERE etablissement_id = $1 AND profil_code = $2",
        )
        .bind(etab)
        .bind(profil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((id,)) = existe else { return Ok(None) };
        let l: Vec<(String, i16)> = sqlx::query_as("SELECT tuile_code, largeur FROM pil_tableau_modele_tuile WHERE etablissement_id = $1 AND modele_id = $2 ORDER BY ordre")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        Ok(Some(l))
    }

    /// Composition en vigueur d'un profil (celle de l'établissement, sinon celle par défaut), pour la modifier. Droit `pilotage.parametrer`.
    /// Le second élément dit si l'établissement a la sienne.
    pub async fn pilotage_modele_composition(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: &str,
    ) -> Result<(Vec<(String, i16)>, bool), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !profil_tableau_valide(profil) {
            return Err(refus("profil de tableau inconnu"));
        }
        Ok(match self.pilotage_modele_lire(etab, profil).await? {
            Some(t) => (t, true),
            None => (
                modele_par_defaut(profil)
                    .into_iter()
                    .map(|(c, l)| (c.to_string(), l))
                    .collect(),
                false,
            ),
        })
    }

    /// Définit (remplace) le modèle de tableau d'un profil pour l'établissement. Droit `pilotage.parametrer`. Chaque tuile doit être un
    /// indicateur visible du catalogue (ni réservé au service, ni masqué) ; largeurs 4, 6, 8 ou 12 ; au plus 20 tuiles.
    pub async fn pilotage_modele_definir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: &str,
        tuiles: &[(String, i16)],
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !profil_tableau_valide(profil) {
            return Err(refus("profil de tableau inconnu"));
        }
        if !composition_valide(tuiles) {
            return Err(refus("composition invalide : 20 tuiles au plus, largeurs 4, 6, 8 ou 12, aucune tuile en double"));
        }
        // Les indicateurs diffusés par l'établissement, et non ceux que l'acteur peut lire lui-même : on compose le tableau des autres.
        let diffuses = self.pilotage_parametrage(etab, acteur, role).await?;
        if tuiles
            .iter()
            .any(|(c, _)| !diffuses.iter().any(|i| !i.masque && &i.code == c))
        {
            return Err(refus("une tuile ne désigne pas un indicateur disponible"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO pil_tableau_modele (id, etablissement_id, profil_code, modifie_par_user_id) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id, profil_code) DO UPDATE SET modifie_le = now(), modifie_par_user_id = EXCLUDED.modifie_par_user_id \
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(profil)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM pil_tableau_modele_tuile WHERE etablissement_id = $1 AND modele_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, (code, largeur)) in tuiles.iter().enumerate() {
            sqlx::query("INSERT INTO pil_tableau_modele_tuile (id, etablissement_id, modele_id, tuile_code, largeur, ordre) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(code)
                .bind(*largeur)
                .bind(i as i16)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }

    /// Rétablit le modèle par défaut du profil (supprime celui de l'établissement). Droit `pilotage.parametrer`.
    pub async fn pilotage_modele_reinitialiser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: &str,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !profil_tableau_valide(profil) {
            return Err(refus("profil de tableau inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "DELETE FROM pil_tableau_modele WHERE etablissement_id = $1 AND profil_code = $2",
        )
        .bind(etab)
        .bind(profil)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Épingle une tuile sur le tableau de la personne (à elle seule). Droit `pilotage.lire` ; l'indicateur doit être visible ; idempotent ;
    /// au plus 12 épingles.
    pub async fn pilotage_epingler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
    ) -> Result<(), EntDbError> {
        let catalogue = self.pilotage_catalogue(etab, acteur, role).await?;
        if !catalogue.iter().any(|i| i.code == code) {
            return Err(refus("indicateur indisponible"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (n, max): (i64, Option<i16>) = sqlx::query_as("SELECT count(*), max(ordre) FROM pil_epingle WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let deja: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM pil_epingle WHERE etablissement_id = $1 AND user_id = $2 AND tuile_code = $3")
            .bind(etab)
            .bind(acteur)
            .bind(code)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if deja.is_some() {
            return Ok(());
        }
        if n as usize >= EPINGLES_MAX {
            return Err(refus("douze épingles au plus"));
        }
        sqlx::query("INSERT INTO pil_epingle (id, etablissement_id, user_id, tuile_code, ordre) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(acteur)
            .bind(code)
            .bind(max.map_or(0, |m| m + 1))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Retire une épingle de la personne (idempotent).
    pub async fn pilotage_desepingler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("DELETE FROM pil_epingle WHERE etablissement_id = $1 AND user_id = $2 AND tuile_code = $3")
            .bind(etab)
            .bind(acteur)
            .bind(code)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            // Rien d'épinglé sous ce code pour cette personne : introuvable (jamais un succès sur une cible inexistante).
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        }
        tx.commit().await.map_err(db)
    }

    /// Les profils que cette personne peut ouvrir. Droit `pilotage.lire`.
    pub async fn pilotage_profils(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<&'static str>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let regle = self
            .a_action_etablissement(etab, acteur, role, Action::PilotageParametrer)
            .await?;
        let dpo = self
            .a_action_etablissement(etab, acteur, role, Action::DroitsArbitrer)
            .await?;
        // Le rôle de session peut être un ancien nom (« vs », « enseignant ») : on compare le nom de référence.
        let role = ent_auth::Role::parse(role).map_or(role, |r| r.as_str());
        Ok(profils_permis(role, regle, dpo))
    }

    /// Compose le tableau d'un profil pour une période : tuiles du modèle (de l'établissement, sinon par défaut) puis épingles de la personne,
    /// valeurs lues par la porte unique. Droit `pilotage.lire`. La consultation est tracée (profil seulement, jamais les valeurs).
    pub async fn pilotage_tableau(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: &str,
        periode: Uuid,
    ) -> Result<Tableau, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !profil_tableau_valide(profil) {
            return Err(refus("profil de tableau inconnu"));
        }
        if !self
            .pilotage_profils(etab, acteur, role)
            .await?
            .contains(&profil)
        {
            return Err(EntDbError::Forbidden);
        }
        let catalogue: Vec<IndicateurCatalogue> =
            self.pilotage_catalogue(etab, acteur, role).await?;
        let (modele, modele_etablissement) = match self.pilotage_modele_lire(etab, profil).await? {
            Some(m) => (m, true),
            None => (
                modele_par_defaut(profil)
                    .into_iter()
                    .map(|(c, l)| (c.to_string(), l))
                    .collect(),
                false,
            ),
        };
        // Un indicateur masqué n'est plus au catalogue : sa tuile garde son nom, jamais un code technique.
        let (mut epingles, noms): (Vec<(String,)>, Vec<(String, String)>) = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let noms = sqlx::query_as("SELECT code, libelle FROM ref_pil_indicateur")
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            let epingles = sqlx::query_as("SELECT tuile_code FROM pil_epingle WHERE etablissement_id = $1 AND user_id = $2 ORDER BY ordre")
                .bind(etab)
                .bind(acteur)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            (epingles, noms)
        };
        epingles.retain(|(c,)| !modele.iter().any(|(m, _)| m == c));
        let mut tuiles = Vec::new();
        let ordre = modele
            .into_iter()
            .map(|(c, l)| (c, l, false))
            .chain(epingles.into_iter().map(|(c,)| (c, 6, true)));
        for (code, largeur, epinglee) in ordre {
            let info = catalogue.iter().find(|i| i.code == code);
            let valeurs = match info {
                None => None,
                Some(_) => match self
                    .pilotage_valeur(etab, acteur, role, &code, periode)
                    .await
                {
                    Ok(v) if !v.is_empty() => Some(v),
                    Ok(_) | Err(EntDbError::Domain(_)) => None,
                    Err(e) => return Err(e),
                },
            };
            tuiles.push(Tuile {
                libelle: noms
                    .iter()
                    .find(|(c, _)| *c == code)
                    .map_or_else(|| code.clone(), |(_, l)| l.clone()),
                code,
                largeur,
                epinglee,
                valeurs,
            });
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_pil_consultation (id, etablissement_id, user_id, intention, refusee, nb_eleves_nommes) VALUES ($1,$2,$3,$4,false,0)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(acteur)
            .bind(format!("tableau.{profil}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Tableau {
            profil: profil.to_string(),
            modele_etablissement,
            tuiles,
        })
    }
}
