//! STR-37 : importer des matières de la nomenclature nationale. La source est le fichier de l'établissement
//! (export STS-web, ou liste « code;libellé ») : aucune nomenclature n'est embarquée. Aperçu d'abord, et jamais
//! de doublon (code, code national ou libellé déjà présents).

use std::collections::HashSet;

use base64::Engine as _;
use ent_auth::Action;
use ent_types::structure_offre::{
    ImporterMatieresDto, LigneImportMatiereDto, RapportImportMatieresDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::{journaliser, publier};
use crate::tenant_tx::TenantTx;

const LIGNES_MAX: usize = 2000;
const OCTETS_MAX: usize = 5_000_000;

/// Couples (code, libellé) du fichier, dans l'ordre.
fn lire_contenu(contenu: &str) -> Result<Vec<(String, String)>, EntDbError> {
    let contenu = contenu.trim_start_matches('\u{feff}').trim();
    let l = if contenu.starts_with('<') {
        ent_echanges::sts_structure::lire(contenu)
            .map_err(|_| EntDbError::SaisieInvalide("fichier STS-web illisible"))?
            .matieres
            .into_iter()
            .map(|m| (m.code, m.libelle))
            .collect::<Vec<_>>()
    } else {
        contenu
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| {
                let mut c = l
                    .split([';', '\t'])
                    .map(|x| x.trim().trim_matches('"').trim());
                (
                    c.next().unwrap_or_default().to_string(),
                    c.next().unwrap_or_default().to_string(),
                )
            })
            // Ligne d'en-tête d'un tableur.
            .filter(|(c, _)| !c.eq_ignore_ascii_case("code"))
            .collect()
    };
    if l.is_empty() {
        return Err(EntDbError::SaisieInvalide("aucune matière dans ce fichier"));
    }
    if l.len() > LIGNES_MAX {
        return Err(EntDbError::SaisieInvalide(
            "2000 matières au plus par fichier",
        ));
    }
    Ok(l)
}

/// Code et libellé acceptables pour une nouvelle matière, sinon la raison.
fn defaut(code: &str, libelle: &str) -> Option<&'static str> {
    if code.is_empty() || code.len() > 20 || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        Some("code national illisible")
    } else if libelle.is_empty() || libelle.chars().count() > 120 {
        Some("libellé absent ou trop long")
    } else {
        None
    }
}

impl PgEnt {
    pub async fn structure_matieres_importer(
        &self,
        a: &Acteur<'_>,
        d: &ImporterMatieresDto,
    ) -> Result<RapportImportMatieresDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        if d.contenu_base64.len() > OCTETS_MAX / 3 * 4 {
            return Err(EntDbError::SaisieInvalide("fichier trop volumineux"));
        }
        let octets = base64::engine::general_purpose::STANDARD
            .decode(&d.contenu_base64)
            .map_err(|_| EntDbError::SaisieInvalide("fichier illisible"))?;
        let texte = ent_echanges::siecle::decoder_xml(&octets).map_err(|_| {
            EntDbError::SaisieInvalide("encodage du fichier non reconnu (enregistrez-le en UTF-8)")
        })?;
        let lues = lire_contenu(&texte)?;
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let presentes: Vec<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT code, code_national, libelle FROM ent_matiere WHERE etablissement_id = $1",
        )
        .bind(e)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let mut codes: HashSet<String> = HashSet::new();
        let mut libelles: HashSet<String> = HashSet::new();
        for (code, national, libelle) in presentes {
            codes.insert(code.to_uppercase());
            codes.extend(national.map(|n| n.to_uppercase()));
            libelles.insert(libelle.to_lowercase());
        }
        let retenus: Option<HashSet<String>> = d
            .codes
            .as_ref()
            .map(|l| l.iter().map(|c| c.to_uppercase()).collect());
        let mut rapport = RapportImportMatieresDto::default();
        for (code, libelle) in lues {
            let code = code.to_uppercase();
            let ecartee = defaut(&code, &libelle).or_else(|| {
                if codes.contains(&code) {
                    Some("code déjà présent")
                } else if libelles.contains(&libelle.to_lowercase()) {
                    Some("libellé déjà présent")
                } else {
                    None
                }
            });
            if ecartee.is_none() {
                codes.insert(code.clone());
                libelles.insert(libelle.to_lowercase());
                if !d.apercu && retenus.as_ref().is_none_or(|r| r.contains(&code)) {
                    sqlx::query(
                        "INSERT INTO ent_matiere (id, etablissement_id, code, libelle, code_national, source_nomenclature)
                         VALUES ($1,$2,$3,$4,$3,'nationale')",
                    )
                    .bind(Uuid::new_v4())
                    .bind(e)
                    .bind(&code)
                    .bind(&libelle)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                    rapport.creees += 1;
                }
            }
            rapport.lignes.push(LigneImportMatiereDto {
                code,
                libelle,
                ecartee: ecartee.map(str::to_string),
            });
        }
        let mut evenements = Vec::new();
        if rapport.creees > 0 {
            let lot = Uuid::new_v4();
            let resume = json!({ "creees": rapport.creees });
            journaliser(
                &mut t,
                a,
                "matiere",
                &lot.to_string(),
                "importees",
                None,
                Some(resume.clone()),
            )
            .await?;
            evenements
                .push(publier(&mut t, a, "referentiel.matieres_importees", lot, resume).await?);
        }
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&evenements);
        Ok(rapport)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_liste_saute_l_en_tete_et_les_lignes_vides() {
        let l = lire_contenu("\u{feff}code;libellé\n\n020100;\"MATHEMATIQUES\"\n070800\tANGLAIS\n")
            .unwrap();
        assert_eq!(
            l,
            vec![
                ("020100".into(), "MATHEMATIQUES".into()),
                ("070800".into(), "ANGLAIS".into())
            ]
        );
        assert!(lire_contenu("  ").is_err());
        assert_eq!(defaut("02 0", "X"), Some("code national illisible"));
        assert_eq!(defaut("020100", ""), Some("libellé absent ou trop long"));
    }
}
