//! Logique d'écran pure de la reprographie (sans Leptos ni réseau), testée en natif. Le serveur décide de tout :
//! ces fonctions ne font qu'annoncer ce que le serveur fera et traduire ses réponses.

use chrono::NaiveDate;
use ent_types::demandes::{
    CibleCopiesDto, DepotCopiesDto, FichierCopiesDto, FinitionsCopiesDto, OeuvreCopiesDto,
    SiteCopiesDto,
};
use uuid::Uuid;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "a_valider" => "À valider",
        "a_imprimer" => "À imprimer",
        "en_impression" => "En impression",
        "prete" => "Prête",
        "retiree" => "Retirée",
        "refusee" => "Refusée",
        "annulee" => "Annulée",
        _ => "En cours",
    }
}

/// Ce que le formulaire sait avant l'envoi : le volume et le circuit annoncés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Annonce {
    pub pages: i64,
    pub exemplaires: i64,
    pub copies: i64,
    /// `None` : imprimé directement ; sinon la raison de la validation.
    pub validation: Option<String>,
}

pub fn annoncer(pages: i64, exemplaires: i64, couleur: bool, site: &SiteCopiesDto) -> Annonce {
    let copies = pages.saturating_mul(exemplaires);
    let validation = if couleur && site.couleur_a_valider {
        Some("la direction doit valider : couleur".to_string())
    } else if copies > i64::from(site.seuil_copies) {
        Some(format!(
            "la direction doit valider : plus de {} copies",
            site.seuil_copies
        ))
    } else {
        None
    };
    Annonce {
        pages,
        exemplaires,
        copies,
        validation,
    }
}

impl Annonce {
    pub fn phrase(&self) -> String {
        format!(
            "{} page(s) × {} exemplaire(s) = {} copie(s). {}.",
            self.pages,
            self.exemplaires,
            self.copies,
            self.validation.clone().map_or_else(
                || "Imprimé sans validation".to_string(),
                |r| {
                    let mut c = r.chars();
                    c.next()
                        .map(|p| p.to_uppercase().collect::<String>() + c.as_str())
                        .unwrap_or_default()
                }
            )
        )
    }
}

/// Tout ce que la personne a saisi.
#[derive(Debug, Clone, Default)]
pub struct Saisie {
    pub site: String,
    pub objet: String,
    pub format: String,
    pub couleur: bool,
    pub recto_verso: bool,
    pub agrafage: bool,
    pub finitions: FinitionsCopiesDto,
    pub consigne: String,
    pub retrait: String,
    pub pour_le: String,
    /// Classes et groupes cochés : (classe, groupe, exemplaires saisis).
    pub cibles: Vec<(Option<Uuid>, Option<Uuid>, String)>,
    /// Exemplaires quand aucune classe n'est cochée.
    pub exemplaires: String,
    pub un_pour_moi: bool,
    pub oeuvre_titre: String,
    pub oeuvre_genre: String,
    pub oeuvre_copiees: String,
    pub oeuvre_pages: String,
    /// La personne confirme envoyer un extrait au-delà du plafond CFC (CRM-41).
    pub cfc_confirme: bool,
}

fn nombre(s: &str) -> Option<i32> {
    s.trim().parse::<i32>().ok().filter(|n| *n >= 1)
}

impl Saisie {
    /// Total des exemplaires, « + 1 pour moi » compris.
    pub fn total_exemplaires(&self) -> i64 {
        let base: i64 = if self.cibles.is_empty() {
            i64::from(nombre(&self.exemplaires).unwrap_or(0))
        } else {
            self.cibles
                .iter()
                .map(|(_, _, n)| i64::from(nombre(n).unwrap_or(0)))
                .sum()
        };
        base + i64::from(self.un_pour_moi)
    }

    /// Contrôles d'écran ; le serveur les refait.
    pub fn composer(&self, fichiers: &[FichierCopiesDto]) -> Result<DepotCopiesDto, String> {
        if fichiers.is_empty() {
            return Err("Ajoutez au moins un fichier à imprimer.".into());
        }
        let site_id = Uuid::parse_str(&self.site).map_err(|_| "Choisissez un site.".to_string())?;
        let objet = self.objet.trim();
        if objet.is_empty() {
            return Err("Donnez un titre à la demande.".into());
        }
        let pour_le = NaiveDate::parse_from_str(&self.pour_le, "%Y-%m-%d")
            .map_err(|_| "Indiquez pour quel jour.".to_string())?;
        let mut cibles = Vec::new();
        for (classe_id, groupe_id, n) in &self.cibles {
            let exemplaires =
                nombre(n).ok_or_else(|| "Chaque classe cochée demande un nombre.".to_string())?;
            cibles.push(CibleCopiesDto {
                classe_id: *classe_id,
                groupe_id: *groupe_id,
                exemplaires,
            });
        }
        if self.un_pour_moi {
            cibles.push(CibleCopiesDto {
                classe_id: None,
                groupe_id: None,
                exemplaires: 1,
            });
        }
        let exemplaires = if cibles.is_empty() {
            Some(
                nombre(&self.exemplaires)
                    .ok_or_else(|| "Indiquez le nombre d'exemplaires.".to_string())?,
            )
        } else {
            None
        };
        let mut oeuvres = Vec::new();
        if !self.oeuvre_titre.trim().is_empty() {
            let copiees = nombre(&self.oeuvre_copiees);
            let total = nombre(&self.oeuvre_pages);
            let (Some(pages_copiees), Some(pages_oeuvre)) = (copiees, total) else {
                return Err("Indiquez les pages copiées et le nombre de pages de l'œuvre.".into());
            };
            let plafond = if self.oeuvre_genre == "revue" { 30 } else { 10 };
            if i64::from(pages_copiees) * 100 > i64::from(pages_oeuvre) * plafond
                && !self.cfc_confirme
            {
                return Err(format!(
                    "Cet extrait dépasse le plafond CFC ({plafond} % de l'œuvre). Cochez la confirmation pour l'envoyer quand même."
                ));
            }
            oeuvres.push(OeuvreCopiesDto {
                genre: if self.oeuvre_genre == "revue" {
                    "revue"
                } else {
                    "livre"
                }
                .into(),
                titre: self.oeuvre_titre.trim().to_string(),
                pages_copiees,
                pages_oeuvre,
            });
        }
        Ok(DepotCopiesDto {
            site_id,
            objet: objet.to_string(),
            fichiers: fichiers.iter().map(|f| f.id).collect(),
            format: if self.format == "a3" { "a3" } else { "a4" }.into(),
            couleur: self.couleur,
            recto_verso: self.recto_verso,
            agrafage: self.agrafage,
            finitions: self.finitions.clone(),
            consigne: Some(self.consigne.trim().to_string()).filter(|c| !c.is_empty()),
            cibles,
            exemplaires,
            pour_le,
            retrait_lieu_id: Uuid::parse_str(&self.retrait).ok(),
            oeuvres,
        })
    }
}

/// Options d'impression écrites en clair pour le réceptionnaire.
pub fn options_en_clair(
    couleur: bool,
    format: &str,
    recto_verso: bool,
    agrafage: bool,
    f: &FinitionsCopiesDto,
) -> String {
    let mut o = vec![
        format.to_uppercase(),
        if couleur { "couleur" } else { "noir et blanc" }.to_string(),
        if recto_verso {
            "recto-verso"
        } else {
            "recto seul"
        }
        .to_string(),
    ];
    for (oui, nom) in [
        (agrafage, "agrafé"),
        (f.perforation, "perforé"),
        (f.plastification, "plastifié"),
        (f.reliure, "relié"),
    ] {
        if oui {
            o.push(nom.to_string());
        }
    }
    o.join(" · ")
}

/// Repère d'échéance dans la file : « En retard » ou « Pour demain ».
pub fn echeance(pour_le: NaiveDate, aujourdhui: NaiveDate) -> Option<&'static str> {
    if pour_le < aujourdhui {
        Some("En retard")
    } else if pour_le == aujourdhui {
        Some("Pour aujourd'hui")
    } else if aujourdhui.succ_opt() == Some(pour_le) {
        Some("Pour demain")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> SiteCopiesDto {
        SiteCopiesDto {
            site_id: Uuid::nil(),
            libelle: "Collège".into(),
            seuil_copies: 500,
            delai_jours: 1,
            couleur_a_valider: true,
            perforation: true,
            plastification: true,
            reliure: true,
            a3: true,
            rappel_retrait_jours: 3,
            conservation_jours: 30,
        }
    }

    #[test]
    fn annonce_du_circuit() {
        assert!(annoncer(2, 28, false, &site()).validation.is_none());
        assert!(annoncer(2, 28, true, &site()).phrase().contains("couleur"));
        assert!(annoncer(20, 28, false, &site()).validation.is_some());
        let mut libre = site();
        libre.couleur_a_valider = false;
        assert!(annoncer(2, 28, true, &libre).validation.is_none());
    }

    #[test]
    fn classe_plus_un_pour_moi() {
        let s = Saisie {
            cibles: vec![(Some(Uuid::nil()), None, "28".into())],
            un_pour_moi: true,
            ..Saisie::default()
        };
        assert_eq!(s.total_exemplaires(), 29);
    }

    #[test]
    fn saisie_incomplete_refusee() {
        let f = [FichierCopiesDto {
            id: Uuid::nil(),
            nom: "a.pdf".into(),
            pages: 1,
            taille: 1,
        }];
        let mut s = Saisie {
            site: Uuid::nil().to_string(),
            ..Saisie::default()
        };
        assert!(s.composer(&[]).unwrap_err().contains("fichier"));
        assert!(s.composer(&f).unwrap_err().contains("titre"));
        s.objet = "Contrôle".into();
        assert!(s.composer(&f).unwrap_err().contains("jour"));
        s.pour_le = "2027-03-01".into();
        assert!(s.composer(&f).unwrap_err().contains("exemplaires"));
        s.exemplaires = "3".into();
        assert_eq!(s.composer(&f).unwrap().exemplaires, Some(3));
    }

    #[test]
    fn extrait_au_dela_du_plafond_cfc_demande_une_confirmation() {
        let f = [FichierCopiesDto {
            id: Uuid::nil(),
            nom: "manuel.pdf".into(),
            pages: 300,
            taille: 1,
        }];
        let mut s = Saisie {
            site: Uuid::nil().to_string(),
            objet: "Manuel".into(),
            pour_le: "2027-03-01".into(),
            exemplaires: "1".into(),
            oeuvre_titre: "Histoire".into(),
            oeuvre_genre: "livre".into(),
            oeuvre_copiees: "300".into(),
            oeuvre_pages: "300".into(),
            ..Saisie::default()
        };
        assert!(s.composer(&f).unwrap_err().contains("CFC"));
        s.cfc_confirme = true;
        assert!(s.composer(&f).is_ok());
        s.cfc_confirme = false;
        s.oeuvre_copiees = "30".into();
        assert!(s.composer(&f).is_ok());
    }

    #[test]
    fn options_et_echeance() {
        let f = FinitionsCopiesDto {
            perforation: true,
            ..FinitionsCopiesDto::default()
        };
        assert_eq!(
            options_en_clair(false, "a4", true, true, &f),
            "A4 · noir et blanc · recto-verso · agrafé · perforé"
        );
        let j = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        assert_eq!(echeance(j, j.succ_opt().unwrap()), Some("En retard"));
        assert_eq!(echeance(j.succ_opt().unwrap(), j), Some("Pour demain"));
        assert_eq!(
            echeance(NaiveDate::from_ymd_opt(2027, 3, 9).unwrap(), j),
            None
        );
    }
}
