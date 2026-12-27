//! Le **moteur d'émission** du socle 7 côté API : le rendu PDF (maison, `ent-pdf`) et le cachet de l'établissement derrière leur
//! interface (`RenduDocument`, `CachetEtablissement`), composés ici pour les routes qui émettent des documents.
//!
//! * **Rendu** : `RenduPdfDocuments` (attestations et bulletins de paie).
//! * **Cachet** : en environnement explicitement non productif (`ENT_ENV` ∈ `ENVS_NON_PROD`, développement, labo, démonstration),
//!   un cachet de développement **qui ne scelle rien** (le PDF est rendu tel quel, clé de référence `dev-non-scelle`). Hors de
//!   ces environnements, fail-closed : `CachetIndisponible`, l'émission est refusée tant que le vrai cachet (clé de
//!   l'établissement, hébergement) n'est pas branché. Le vrai cachet se substitue ici sans toucher aux routes.

use ent_db::documents::{
    CachetEtablissement, CachetIndisponible, ErreurCachet, RenduDocument, Scelle,
};
use ent_db::documents_pdf::RenduPdfDocuments;
use ent_db::documents_repo::Moteur;
use uuid::Uuid;

use crate::routes::ENVS_NON_PROD;

/// Cachet de développement et de démonstration : n'apporte aucune garantie d'intégrité, et le dit dans sa référence.
#[derive(Debug, Default, Clone, Copy)]
pub struct CachetDeveloppement;

impl CachetEtablissement for CachetDeveloppement {
    fn sceller(&self, _etablissement: Uuid, pdf: &[u8]) -> Result<Scelle, ErreurCachet> {
        Ok(Scelle {
            octets: pdf.to_vec(),
            cle_ref: "dev-non-scelle".into(),
        })
    }
}

/// Vrai si `ENT_ENV` désigne explicitement un environnement non productif.
pub(crate) fn non_prod(env: Option<&str>) -> bool {
    env.map(|e| e.trim().to_ascii_lowercase())
        .is_some_and(|v| ENVS_NON_PROD.contains(&v.as_str()))
}

/// Les éléments du moteur, tenus ensemble pour prêter un `Moteur` le temps d'une requête.
pub struct MoteurDocuments {
    rendu: RenduPdfDocuments,
    cachet_dev: CachetDeveloppement,
    cachet_absent: CachetIndisponible,
    dev: bool,
    url_verification: String,
}

impl MoteurDocuments {
    pub fn depuis_env() -> Self {
        Self::avec(
            std::env::var("ENT_ENV").ok().as_deref(),
            std::env::var("ENT_URL_VERIFICATION").ok(),
        )
    }

    fn avec(env: Option<&str>, url: Option<String>) -> Self {
        MoteurDocuments {
            rendu: RenduPdfDocuments,
            cachet_dev: CachetDeveloppement,
            cachet_absent: CachetIndisponible,
            dev: non_prod(env),
            url_verification: url.unwrap_or_else(|| "https://scolia.fr/verifier".into()),
        }
    }

    pub fn moteur(&self) -> Moteur<'_> {
        let cachet: &dyn CachetEtablissement = if self.dev {
            &self.cachet_dev
        } else {
            &self.cachet_absent
        };
        Moteur {
            rendu: &self.rendu as &dyn RenduDocument,
            cachet,
            url_verification: &self.url_verification,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_cachet_de_dev_ne_sert_qu_hors_production() {
        let id = Uuid::nil();
        for env in ["dev", " LABO ", "test", "local", "lab"] {
            let m = MoteurDocuments::avec(Some(env), None);
            assert!(m.moteur().cachet.sceller(id, b"%PDF").is_ok(), "{env}");
        }
        for env in [
            None,
            Some(""),
            Some("prod"),
            Some("production"),
            Some("staging"),
        ] {
            let m = MoteurDocuments::avec(env, None);
            assert!(
                m.moteur().cachet.sceller(id, b"%PDF").is_err(),
                "{env:?} doit refuser"
            );
        }
    }

    #[test]
    fn le_cachet_de_dev_le_dit_et_ne_change_pas_le_pdf() {
        let s = CachetDeveloppement.sceller(Uuid::nil(), b"%PDF-x").unwrap();
        assert_eq!(s.octets, b"%PDF-x");
        assert_eq!(s.cle_ref, "dev-non-scelle");
    }
}
