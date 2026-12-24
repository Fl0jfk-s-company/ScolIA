//! Mentions légales et informations de confidentialité : réglage par la direction, lecture publique.
//!
//! La lecture publique ne sert que des informations que la loi impose de publier (éditeur, directeur de publication,
//! hébergeur, contacts de l'établissement, contact du délégué à la protection des données) et la mention
//! d'information des familles **seulement** quand elle a été publiée et qu'elle est à jour.

use ent_auth::Action;
use ent_types::mentions::{
    MentionsPubliquesDto, MentionsReglageDto, MentionsSaisieDto, RubriqueConfidentialiteDto,
};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::net;
use crate::tenant_tx::TenantTx;

fn siret(v: Option<&str>) -> Result<Option<String>, EntDbError> {
    let Some(s) = net(v, 20)? else {
        return Ok(None);
    };
    let chiffres: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if chiffres.len() == 14 && chiffres.bytes().all(|b| b.is_ascii_digit()) {
        Ok(Some(chiffres))
    } else {
        Err(invalide())
    }
}

fn valider(s: &MentionsSaisieDto) -> Result<MentionsSaisieDto, EntDbError> {
    Ok(MentionsSaisieDto {
        editeur_nom: net(s.editeur_nom.as_deref(), 200)?,
        forme_juridique: net(s.forme_juridique.as_deref(), 120)?,
        siret: siret(s.siret.as_deref())?,
        directeur_publication: net(s.directeur_publication.as_deref(), 200)?,
        hebergeur_nom: net(s.hebergeur_nom.as_deref(), 200)?,
        hebergeur_adresse: net(s.hebergeur_adresse.as_deref(), 400)?,
        hebergeur_telephone: net(s.hebergeur_telephone.as_deref(), 32)?,
        complement_mentions: net(s.complement_mentions.as_deref(), 4000)?,
        complement_confidentialite: net(s.complement_confidentialite.as_deref(), 8000)?,
        version_attendue: s.version_attendue,
    })
}

async fn lire(conn: &mut PgConnection, etab: Uuid) -> Result<(MentionsSaisieDto, i32), EntDbError> {
    let l = sqlx::query(
        "SELECT editeur_nom, forme_juridique, siret, directeur_publication, hebergeur_nom, hebergeur_adresse,
                hebergeur_telephone, complement_mentions, complement_confidentialite, version
           FROM ent_etablissement_mentions WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(match l {
        None => (MentionsSaisieDto::default(), 0),
        Some(r) => (
            MentionsSaisieDto {
                editeur_nom: r.get("editeur_nom"),
                forme_juridique: r.get("forme_juridique"),
                siret: r.get("siret"),
                directeur_publication: r.get("directeur_publication"),
                hebergeur_nom: r.get("hebergeur_nom"),
                hebergeur_adresse: r.get("hebergeur_adresse"),
                hebergeur_telephone: r.get("hebergeur_telephone"),
                complement_mentions: r.get("complement_mentions"),
                complement_confidentialite: r.get("complement_confidentialite"),
                version_attendue: None,
            },
            r.get("version"),
        ),
    })
}

/// Nom, adresse, téléphone, courriel et UAI du profil de l'établissement (source unique).
async fn profil(conn: &mut PgConnection, etab: Uuid) -> Result<MentionsPubliquesDto, EntDbError> {
    let l = sqlx::query(
        "SELECT nom_officiel, adresse, telephone, courriel_contact, uai
           FROM ent_etablissement_profil WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(match l {
        None => MentionsPubliquesDto::default(),
        Some(r) => MentionsPubliquesDto {
            etablissement: r.get("nom_officiel"),
            adresse: r.get("adresse"),
            telephone: r.get("telephone"),
            courriel: r.get("courriel_contact"),
            uai: r.get("uai"),
            ..Default::default()
        },
    })
}

/// Informations obligatoires encore absentes (LCEN, article 6, III). Pure.
pub fn manquants(s: &MentionsSaisieDto, profil: &MentionsPubliquesDto) -> Vec<String> {
    let vide = |v: &Option<String>| v.as_deref().is_none_or(|t| t.trim().is_empty());
    let mut m = Vec::new();
    if vide(&s.editeur_nom) && vide(&profil.etablissement) {
        m.push("le nom de l'éditeur ou le nom officiel de l'établissement");
    }
    if vide(&profil.adresse) {
        m.push("l'adresse (profil de l'établissement)");
    }
    if vide(&profil.telephone) && vide(&profil.courriel) {
        m.push("un téléphone ou un courriel de contact (profil de l'établissement)");
    }
    if vide(&s.directeur_publication) {
        m.push("le directeur de la publication");
    }
    if vide(&s.hebergeur_nom) || vide(&s.hebergeur_adresse) {
        m.push("le nom et l'adresse de l'hébergeur");
    }
    m.into_iter().map(str::to_string).collect()
}

impl PgEnt {
    /// Réglage des mentions, pour la direction.
    pub async fn mentions_reglage(&self, a: &Acteur<'_>) -> Result<MentionsReglageDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let (saisie, version) = lire(&mut tx, a.etablissement_id).await?;
        let p = profil(&mut tx, a.etablissement_id).await?;
        tx.commit().await.map_err(db)?;
        let manquants = manquants(&saisie, &p);
        // Texte visible de tous : qui l'a changé et quand reste au journal.
        self.audit_compte(
            a.etablissement_id,
            a.user_id,
            a.role,
            "mentions_publiques_modifiees",
            "Mentions légales et confidentialité modifiées",
            serde_json::json!({ "version": version }),
        )
        .await;
        Ok(MentionsReglageDto {
            saisie,
            version,
            manquants,
        })
    }

    /// Enregistre les mentions ; une version lue périmée est refusée (conflit).
    pub async fn mentions_definir(
        &self,
        a: &Acteur<'_>,
        s: MentionsSaisieDto,
    ) -> Result<MentionsReglageDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let v = valider(&s)?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let ecrites = sqlx::query(
            "INSERT INTO ent_etablissement_mentions
                (etablissement_id, editeur_nom, forme_juridique, siret, directeur_publication, hebergeur_nom,
                 hebergeur_adresse, hebergeur_telephone, complement_mentions, complement_confidentialite, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
             ON CONFLICT (etablissement_id) DO UPDATE SET
                editeur_nom = EXCLUDED.editeur_nom, forme_juridique = EXCLUDED.forme_juridique,
                siret = EXCLUDED.siret, directeur_publication = EXCLUDED.directeur_publication,
                hebergeur_nom = EXCLUDED.hebergeur_nom, hebergeur_adresse = EXCLUDED.hebergeur_adresse,
                hebergeur_telephone = EXCLUDED.hebergeur_telephone,
                complement_mentions = EXCLUDED.complement_mentions,
                complement_confidentialite = EXCLUDED.complement_confidentialite,
                version = ent_etablissement_mentions.version + 1,
                modifie_par = EXCLUDED.modifie_par, modifie_le = now()
             WHERE $12::int IS NULL OR ent_etablissement_mentions.version = $12",
        )
        .bind(a.etablissement_id)
        .bind(&v.editeur_nom)
        .bind(&v.forme_juridique)
        .bind(&v.siret)
        .bind(&v.directeur_publication)
        .bind(&v.hebergeur_nom)
        .bind(&v.hebergeur_adresse)
        .bind(&v.hebergeur_telephone)
        .bind(&v.complement_mentions)
        .bind(&v.complement_confidentialite)
        .bind(a.user_id)
        .bind(v.version_attendue)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if ecrites == 0 {
            return Err(conflit());
        }
        let (saisie, version) = lire(&mut tx, a.etablissement_id).await?;
        let p = profil(&mut tx, a.etablissement_id).await?;
        tx.commit().await.map_err(db)?;
        let manquants = manquants(&saisie, &p);
        // Texte visible de tous : qui l'a changé et quand reste au journal.
        self.audit_compte(
            a.etablissement_id,
            a.user_id,
            a.role,
            "mentions_publiques_modifiees",
            "Mentions légales et confidentialité modifiées",
            serde_json::json!({ "version": version }),
        )
        .await;
        Ok(MentionsReglageDto {
            saisie,
            version,
            manquants,
        })
    }

    /// Ce que n'importe qui peut lire, sans compte.
    pub async fn mentions_publiques(&self, etab: Uuid) -> Result<MentionsPubliquesDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (s, _) = lire(&mut tx, etab).await?;
        let mut p = profil(&mut tx, etab).await?;
        let dpo: Option<String> = sqlx::query_scalar(
            "SELECT dpo_contact FROM rgp_gouvernance WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        let mention = self.mention_tx(&mut tx, etab, "familles").await?;
        tx.commit().await.map_err(db)?;
        p.editeur_nom = s.editeur_nom.or_else(|| p.etablissement.clone());
        p.forme_juridique = s.forme_juridique;
        p.siret = s.siret;
        p.directeur_publication = s.directeur_publication;
        p.hebergeur_nom = s.hebergeur_nom;
        p.hebergeur_adresse = s.hebergeur_adresse;
        p.hebergeur_telephone = s.hebergeur_telephone;
        p.complement_mentions = s.complement_mentions;
        p.complement_confidentialite = s.complement_confidentialite;
        p.dpo_contact = dpo;
        if mention.a_jour {
            p.rubriques = mention
                .sections
                .into_iter()
                .map(|r| RubriqueConfidentialiteDto {
                    titre: r.titre,
                    lignes: r.lignes,
                })
                .collect();
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_siret_a_quatorze_chiffres_espaces_toleres() {
        assert_eq!(
            siret(Some("123 456 789 00012")).unwrap().as_deref(),
            Some("12345678900012")
        );
        assert_eq!(siret(Some("  ")).unwrap(), None);
        assert!(siret(Some("1234")).is_err());
        assert!(siret(Some("1234567890001A")).is_err());
    }

    #[test]
    fn ce_qui_manque_est_dit_et_rien_n_est_suppose() {
        let vide = manquants(
            &MentionsSaisieDto::default(),
            &MentionsPubliquesDto::default(),
        );
        assert_eq!(vide.len(), 5);
        let s = MentionsSaisieDto {
            directeur_publication: Some("Camille Martin".into()),
            hebergeur_nom: Some("Hébergeur".into()),
            hebergeur_adresse: Some("1 rue du Test".into()),
            ..Default::default()
        };
        let p = MentionsPubliquesDto {
            etablissement: Some("Lycée de test".into()),
            adresse: Some("2 rue du Test".into()),
            courriel: Some("contact@exemple.fr".into()),
            ..Default::default()
        };
        assert!(manquants(&s, &p).is_empty());
    }
}
