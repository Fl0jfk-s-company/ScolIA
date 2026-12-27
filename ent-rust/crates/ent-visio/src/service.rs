//! Choix du service média et **garde-fou de production** (lot VI0) : le service simulé ne peut pas être activé en production.
//!
//! Deux verrous indépendants, tous les deux nécessaires : (1) le code du simulateur n'est compilé qu'avec la feature
//! `labo` / `simule`, absente de l'image de production ; (2) `ENT_ENV` doit désigner explicitement un environnement non
//! productif (absent, vide ou inconnu : production).

/// Service média retenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    LiveKit,
    Simule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusService {
    SimuleEnProduction,
    SimuleNonCompile,
    Inconnu,
}

impl RefusService {
    pub fn message(self) -> &'static str {
        match self {
            RefusService::SimuleEnProduction => {
                "ENT_VISIO_SERVICE=simule est interdit en production (ENT_ENV doit valoir lab, labo, dev, local ou test)"
            }
            RefusService::SimuleNonCompile => {
                "ENT_VISIO_SERVICE=simule : le service simulé n'est pas compilé dans ce binaire (feature labo)"
            }
            RefusService::Inconnu => "ENT_VISIO_SERVICE doit valoir « livekit » ou « simule »",
        }
    }
}

/// `demande` = `ENT_VISIO_SERVICE` ; `env_non_prod` = verdict sur `ENT_ENV` ; `simule_compile` = feature présente.
pub fn choisir(
    demande: Option<&str>,
    env_non_prod: bool,
    simule_compile: bool,
) -> Result<Service, RefusService> {
    match demande.map(|d| d.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("livekit") => Ok(Service::LiveKit),
        Some("simule") if !env_non_prod => Err(RefusService::SimuleEnProduction),
        Some("simule") if !simule_compile => Err(RefusService::SimuleNonCompile),
        Some("simule") => Ok(Service::Simule),
        Some(_) => Err(RefusService::Inconnu),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_simule_est_impossible_en_production() {
        for compile in [false, true] {
            assert_eq!(
                choisir(Some("simule"), false, compile),
                Err(RefusService::SimuleEnProduction)
            );
            assert_eq!(
                choisir(Some(" SIMULE "), false, compile),
                Err(RefusService::SimuleEnProduction)
            );
        }
        assert_eq!(
            choisir(Some("simule"), true, false),
            Err(RefusService::SimuleNonCompile)
        );
        assert_eq!(choisir(Some("simule"), true, true), Ok(Service::Simule));
    }

    #[test]
    fn par_defaut_le_vrai_serveur() {
        assert_eq!(choisir(None, false, false), Ok(Service::LiveKit));
        assert_eq!(choisir(Some("livekit"), true, true), Ok(Service::LiveKit));
        assert_eq!(choisir(Some("faux"), true, true), Err(RefusService::Inconnu));
    }
}
