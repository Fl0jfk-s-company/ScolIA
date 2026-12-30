//! Socle 32, lot ET4 — **liens et pages** d'un espace (`32_BUREAUTIQUE.md` §10 ; nature `lien` et `page` de l'élément).
//! Sans fichier : ni quota, ni analyse antivirus, ni version. Mêmes droits que le dépôt (contribuer pour créer), puis
//! l'auteur ou l'animateur pour modifier. Un nom est unique dans son dossier, comme pour un fichier. Le texte d'une page
//! est du **texte simple** : il n'est jamais interprété comme du HTML.

use crate::espaces::*;
use crate::espaces_contenu::*;
use crate::espaces_service::*;
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

pub const URL_MAX: usize = 2000;
pub const TEXTE_MAX: usize = 20000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NoteVue {
    pub id: Uuid,
    pub nature: String,
    pub nom: String,
    pub url: Option<String>,
    pub texte: Option<String>,
    pub peut_modifier: bool,
}

/// Adresse web acceptée : `http(s)`, sans espace ni caractère de contrôle, sans identifiant dans l'adresse.
pub fn url_propre(brute: &str) -> Result<String, &'static str> {
    let u = brute.trim();
    if u.chars().count() > URL_MAX {
        return Err("Cette adresse est trop longue.");
    }
    let reste = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"));
    let Some(reste) = reste else {
        return Err("L'adresse doit commencer par https:// ou http://.");
    };
    let hote = reste.split(['/', '?', '#']).next().unwrap_or_default();
    if hote.is_empty()
        || hote.contains('@')
        || u.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Cette adresse n'est pas valide.");
    }
    Ok(u.to_string())
}

/// Texte d'une page : fins de ligne normalisées, caractères de contrôle retirés, non vide et borné.
pub fn texte_propre(brut: &str) -> Result<String, &'static str> {
    let t: String = brut
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        return Err("La page est vide.");
    }
    if t.chars().count() > TEXTE_MAX {
        return Err("La page est trop longue (20 000 caractères au plus).");
    }
    Ok(t)
}

fn contenu_de(
    nature: &str,
    url: Option<&str>,
    texte: Option<&str>,
) -> Result<(Option<String>, Option<String>), EntDbError> {
    match nature {
        "lien" => Ok((
            Some(url_propre(url.unwrap_or_default()).map_err(invalide)?),
            None,
        )),
        "page" => Ok((
            None,
            Some(texte_propre(texte.unwrap_or_default()).map_err(invalide)?),
        )),
        _ => Err(invalide("On ajoute un lien ou une page.")),
    }
}

impl PgEnt {
    #[allow(clippy::too_many_arguments)]
    pub async fn espaces_note_creer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        dossier_id: Option<Uuid>,
        nature: &str,
        nom: &str,
        url: Option<&str>,
        texte: Option<&str>,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteVue, EntDbError> {
        let propre = nom_propre(nom, NOM_FICHIER_MAX).map_err(invalide)?;
        let (url, texte) = contenu_de(nature, url, texte)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        if let Some(d) = dossier_id {
            let dl = dossier_ligne(&mut tx, etab, d, false)
                .await?
                .ok_or_else(introuvable)?;
            if dl.supprime || dl.espace_id != espace_id {
                return Err(introuvable());
            }
        }
        let (e, acces) = mon_acces_espace(&mut tx, etab, espace_id, moi, jour, dossier_id).await?;
        exiger_ouvert(&e)?;
        if !acces.ecrit() {
            return Err(interdit("Vous ne pouvez rien ajouter ici."));
        }
        let normalise = nom_normalise(&propre);
        let noms = noms_elements(&mut tx, etab, espace_id, dossier_id).await?;
        if noms.contains_key(&normalise) {
            return Err(conflit("Un élément de ce nom existe déjà dans ce dossier."));
        }
        if noms.len() as i64 >= ELEMENTS_PAR_DOSSIER_MAX {
            return Err(conflit(
                "Ce dossier contient déjà le nombre maximal d'éléments.",
            ));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_espace_element
                (id, etablissement_id, espace_id, dossier_id, nature, nom, nom_normalise, auteur_personne_id, etat,
                 url, texte, cree_le, modifie_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'disponible', $9, $10, $11, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(espace_id)
        .bind(dossier_id)
        .bind(nature)
        .bind(&propre)
        .bind(&normalise)
        .bind(moi.personne)
        .bind(&url)
        .bind(&texte)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = r {
            return Err(if est_unicite(&e) {
                conflit("Un élément de ce nom existe déjà dans ce dossier.")
            } else {
                db(e)
            });
        }
        toucher_activite(&mut tx, etab, espace_id, maintenant).await?;
        journaliser(
            &mut tx,
            etab,
            Some(espace_id),
            Some(id),
            Some(moi.personne),
            "element.ajoute",
            Some(nature),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(NoteVue {
            id,
            nature: nature.into(),
            nom: propre,
            url,
            texte,
            peut_modifier: true,
        })
    }

    /// Lit un lien ou une page : mêmes droits de lecture que tout élément.
    pub async fn espaces_note_lire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteVue, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (el, e, acces) =
            acces_element(&mut tx, etab, element_id, moi, jour, false, false).await?;
        let r = sqlx::query("SELECT nature, url, texte FROM ent_espace_element WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(element_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let nature: String = r.get(0);
        if nature != "lien" && nature != "page" {
            return Err(introuvable());
        }
        let ouvert = e.etat == "ouvert" || e.etat == "propose";
        let peut_modifier = ouvert
            && (acces.anime()
                || (el.auteur == moi.personne && acces.role.is_some_and(|r| r.peut_contribuer())));
        tx.commit().await.map_err(db)?;
        Ok(NoteVue {
            id: element_id,
            nature,
            nom: el.nom,
            url: r.get(1),
            texte: r.get(2),
            peut_modifier,
        })
    }

    pub async fn espaces_note_modifier(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        url: Option<&str>,
        texte: Option<&str>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (el, e, acces) =
            acces_element(&mut tx, etab, element_id, moi, jour, true, false).await?;
        exiger_ouvert(&e)?;
        if !(acces.anime()
            || (el.auteur == moi.personne && acces.role.is_some_and(|r| r.peut_contribuer())))
        {
            return Err(interdit(
                "Seul l'animateur ou l'auteur peut modifier cet élément.",
            ));
        }
        let nature: String = sqlx::query_scalar(
            "SELECT nature FROM ent_espace_element WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(element_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (url, texte) = contenu_de(&nature, url, texte)?;
        sqlx::query("UPDATE ent_espace_element SET url = $3, texte = $4, modifie_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(element_id)
            .bind(url)
            .bind(texte)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        toucher_activite(&mut tx, etab, el.espace_id, maintenant).await?;
        journaliser(
            &mut tx,
            etab,
            Some(el.espace_id),
            Some(element_id),
            Some(moi.personne),
            "element.modifie",
            Some(&nature),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_et_textes() {
        assert_eq!(
            url_propre("  https://exemple.fr/a?b=1 ").unwrap(),
            "https://exemple.fr/a?b=1"
        );
        for mauvaise in [
            "javascript:alert(1)",
            "data:text/html,x",
            "https://",
            "https://a:b@exemple.fr",
            "https://ex emple.fr",
            "//exemple.fr",
        ] {
            assert!(url_propre(mauvaise).is_err(), "{mauvaise}");
        }
        assert_eq!(texte_propre(" a\r\nb\u{0} ").unwrap(), "a\nb");
        assert!(texte_propre("  ").is_err());
        assert!(texte_propre(&"x".repeat(TEXTE_MAX + 1)).is_err());
    }
}
