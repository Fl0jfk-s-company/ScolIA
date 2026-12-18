//! Déclaration des connecteurs et catalogue (§6.2).

use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Famille {
    Siecle,
    Sts,
    Aaf,
    Onde,
    Gar,
    Tableur,
    Edt,
    Banque,
    Ical,
    OneRoster,
    Scolia,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sens {
    Entrant,
    Sortant,
    /// Compte rendu d'une sortie (rejets LSU, BEE, GAR).
    Retour,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Canal {
    DepotManuel,
    Sftp,
    WebService,
    ReceptionCentrale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfilEtab {
    Public2d,
    PriveContrat2d,
    HorsContrat,
    Agricole,
    PremierDegre,
}

/// Statut d'un connecteur. `Bloque` : il figure au catalogue (l'écran montre la raison) mais
/// ne peut pas être activé : on ne code pas un format deviné.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatutConnecteur {
    Disponible,
    /// Lu sur des jeux d'or, avant la recette de trois établissements pilotes.
    Experimental,
    Bloque {
        raison: &'static str,
    },
}

#[derive(Debug, Clone)]
pub struct ConnecteurDecl {
    /// Code stable : `siecle.bee.eleves`, `tableur.eleves`, `gar.alimentation`…
    pub code: &'static str,
    pub famille: Famille,
    pub sens: Sens,
    /// Versions de format comprises ; toute autre est refusée (R-X5).
    pub versions: &'static [&'static str],
    pub profils: &'static [ProfilEtab],
    pub canaux: &'static [Canal],
    /// UAI du fichier obligatoire (garde-fou d'identité).
    pub uai_obligatoire: bool,
    /// Année scolaire du fichier obligatoire.
    pub annee_obligatoire: bool,
    /// Taille maximale du fichier brut, en octets.
    pub taille_max: u64,
    pub statut: StatutConnecteur,
}

impl ConnecteurDecl {
    /// Peut-on activer ce connecteur pour un établissement de ce profil ?
    pub fn activable(&self, profil: ProfilEtab) -> bool {
        !matches!(self.statut, StatutConnecteur::Bloque { .. }) && self.profils.contains(&profil)
    }

    pub fn comprend_version(&self, v: &str) -> bool {
        self.versions.contains(&v)
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ErreurCatalogue {
    #[error("code de connecteur en double : {0}")]
    CodeEnDouble(String),
    #[error("connecteur {0} : code vide")]
    CodeVide(String),
    #[error("connecteur {0} : aucune version déclarée (un connecteur non bloqué en exige une)")]
    SansVersion(String),
    #[error("connecteur {0} : raison de blocage vide")]
    RaisonVide(String),
    #[error("connecteur {0} : aucun canal déclaré")]
    SansCanal(String),
}

/// Catalogue validé : codes uniques, versions déclarées, raison de blocage lisible.
#[derive(Debug, Clone)]
pub struct Catalogue {
    connecteurs: Vec<ConnecteurDecl>,
}

impl Catalogue {
    pub fn nouveau(connecteurs: Vec<ConnecteurDecl>) -> Result<Self, ErreurCatalogue> {
        let mut vus = HashSet::new();
        for c in &connecteurs {
            if c.code.trim().is_empty() {
                return Err(ErreurCatalogue::CodeVide(c.code.to_string()));
            }
            if !vus.insert(c.code) {
                return Err(ErreurCatalogue::CodeEnDouble(c.code.to_string()));
            }
            if c.canaux.is_empty() {
                return Err(ErreurCatalogue::SansCanal(c.code.to_string()));
            }
            match &c.statut {
                StatutConnecteur::Bloque { raison } if raison.trim().is_empty() => {
                    return Err(ErreurCatalogue::RaisonVide(c.code.to_string()))
                }
                StatutConnecteur::Bloque { .. } => {}
                _ if c.versions.is_empty() => {
                    return Err(ErreurCatalogue::SansVersion(c.code.to_string()))
                }
                _ => {}
            }
        }
        Ok(Self { connecteurs })
    }

    pub fn trouver(&self, code: &str) -> Option<&ConnecteurDecl> {
        self.connecteurs.iter().find(|c| c.code == code)
    }

    pub fn tous(&self) -> &[ConnecteurDecl] {
        &self.connecteurs
    }

    /// Connecteurs qu'un établissement de ce profil peut activer.
    pub fn activables(&self, profil: ProfilEtab) -> impl Iterator<Item = &ConnecteurDecl> {
        self.connecteurs.iter().filter(move |c| c.activable(profil))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(code: &'static str, statut: StatutConnecteur) -> ConnecteurDecl {
        ConnecteurDecl {
            code,
            famille: Famille::Tableur,
            sens: Sens::Entrant,
            versions: &["v1"],
            profils: &[ProfilEtab::HorsContrat],
            canaux: &[Canal::DepotManuel],
            uai_obligatoire: false,
            annee_obligatoire: false,
            taille_max: 1024,
            statut,
        }
    }

    #[test]
    fn code_en_double_refuse() {
        let r = Catalogue::nouveau(vec![
            decl("a", StatutConnecteur::Disponible),
            decl("a", StatutConnecteur::Disponible),
        ]);
        assert_eq!(r.unwrap_err(), ErreurCatalogue::CodeEnDouble("a".into()));
    }

    #[test]
    fn bloque_sans_raison_refuse_et_sans_version_toleree() {
        let mut b = decl("b", StatutConnecteur::Bloque { raison: " " });
        assert!(matches!(
            Catalogue::nouveau(vec![b.clone()]),
            Err(ErreurCatalogue::RaisonVide(_))
        ));
        b.statut = StatutConnecteur::Bloque {
            raison: "spécification AAF non reçue",
        };
        b.versions = &[];
        assert!(Catalogue::nouveau(vec![b]).is_ok());
    }

    #[test]
    fn disponible_sans_version_refuse() {
        let mut d = decl("c", StatutConnecteur::Disponible);
        d.versions = &[];
        assert!(matches!(
            Catalogue::nouveau(vec![d]),
            Err(ErreurCatalogue::SansVersion(_))
        ));
    }

    #[test]
    fn un_connecteur_bloque_n_est_pas_activable() {
        let c = Catalogue::nouveau(vec![
            decl("ok", StatutConnecteur::Disponible),
            decl(
                "aaf",
                StatutConnecteur::Bloque {
                    raison: "convention non signée",
                },
            ),
        ])
        .unwrap();
        let codes: Vec<_> = c
            .activables(ProfilEtab::HorsContrat)
            .map(|d| d.code)
            .collect();
        assert_eq!(codes, ["ok"]);
        assert_eq!(c.activables(ProfilEtab::Public2d).count(), 0);
        assert!(c.trouver("aaf").is_some());
    }
}
