//! Accès à l'inclusion (socle 35) : ce que l'appelant peut faire dans l'inclusion, tel que le serveur le dit
//! (`GET /inclusion/mes-acces`). **Menu seulement** : chaque route revérifie, et un refus (403) reste un refus.
//! Source unique de l'entrée de menu ; un échec de la sonde = pas d'entrée (jamais une entrée devinée).

use ent_types::inclusion::MesAccesInclusionDto;

/// Capacités de l'appelant (vides tant que la sonde n'a pas répondu).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccesInclusion {
    dto: MesAccesInclusionDto,
}

impl AccesInclusion {
    pub fn new(dto: MesAccesInclusionDto) -> Self {
        Self { dto }
    }

    /// Gère l'inclusion : par le droit (direction) ou comme référent désigné.
    pub fn gere(&self) -> bool {
        matches!(self.dto.gestion.as_deref(), Some("droit" | "referent"))
    }

    /// Gère par le droit (direction), pas comme simple référent : seule la direction change le mode du document et
    /// désigne les référents. Affichage seulement, le serveur décide.
    pub fn direction(&self) -> bool {
        self.dto.gestion.as_deref() == Some("droit")
    }

    pub fn coordonnateur_upe2a(&self) -> bool {
        self.dto.coordonnateur_upe2a
    }

    pub fn accompagnant(&self) -> bool {
        self.dto.accompagnant
    }

    pub fn lecture_mesures(&self) -> bool {
        self.dto.lecture_mesures
    }

    pub fn famille(&self) -> bool {
        self.dto.famille
    }

    pub fn eleve(&self) -> bool {
        self.dto.eleve
    }

    /// Au moins une capacité : l'entrée « Inclusion » est proposée.
    pub fn a_une_entree(&self) -> bool {
        self.gere()
            || self.coordonnateur_upe2a()
            || self.accompagnant()
            || self.lecture_mesures()
            || self.famille()
            || self.eleve()
            || self.invite()
    }

    pub fn invite(&self) -> bool {
        self.dto.invite
    }

    /// Phrases lisibles des capacités, dans un ordre stable (page d'accueil du module).
    pub fn phrases(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        match self.dto.gestion.as_deref() {
            Some("droit") => v.push("Vous gérez l'inclusion de l'établissement (direction)."),
            Some("referent") => v.push("Vous êtes référent ou référente de l'inclusion."),
            _ => {}
        }
        if self.coordonnateur_upe2a() {
            v.push("Vous coordonnez le dispositif UPE2A.");
        }
        if self.accompagnant() {
            v.push("Vous accompagnez des élèves (affectation en cours).");
        }
        if self.lecture_mesures() {
            v.push("Vous pouvez consulter les aménagements des élèves que vous suivez.");
        }
        if self.famille() {
            v.push("Vous êtes responsable d'un ou plusieurs élèves : vous voyez leurs convocations et leurs aménagements.");
        }
        if self.eleve() {
            v.push("Vous consultez vos propres aménagements.");
        }
        if self.invite() {
            v.push("Vous êtes invité à consulter des dossiers désignés par l'établissement.");
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dto(f: impl FnOnce(&mut MesAccesInclusionDto)) -> AccesInclusion {
        let mut d = MesAccesInclusionDto::default();
        f(&mut d);
        AccesInclusion::new(d)
    }

    #[test]
    fn sans_capacite_pas_d_entree_ni_de_phrase() {
        let a = AccesInclusion::default();
        assert!(!a.a_une_entree());
        assert!(a.phrases().is_empty());
    }

    #[test]
    fn chaque_capacite_ouvre_l_entree_et_dit_pourquoi() {
        let cas: Vec<AccesInclusion> = vec![
            dto(|d| d.gestion = Some("droit".into())),
            dto(|d| d.gestion = Some("referent".into())),
            dto(|d| d.coordonnateur_upe2a = true),
            dto(|d| d.accompagnant = true),
            dto(|d| d.lecture_mesures = true),
            dto(|d| d.famille = true),
            dto(|d| d.eleve = true),
        ];
        for a in cas {
            assert!(a.a_une_entree(), "{a:?}");
            assert_eq!(a.phrases().len(), 1, "{a:?}");
        }
    }

    #[test]
    fn seule_la_gestion_par_le_droit_est_la_direction() {
        assert!(dto(|d| d.gestion = Some("droit".into())).direction());
        assert!(!dto(|d| d.gestion = Some("referent".into())).direction());
        assert!(!AccesInclusion::default().direction());
    }

    #[test]
    fn une_gestion_inconnue_n_ouvre_rien() {
        assert!(!dto(|d| d.gestion = Some("autre".into())).a_une_entree());
    }

    #[test]
    fn le_json_du_serveur_se_lit_avec_ou_sans_champs() {
        let d: MesAccesInclusionDto = serde_json::from_str(
            r#"{"gestion":null,"coordonnateur_upe2a":false,"accompagnant":true,"lecture_mesures":false,"famille":false,"eleve":false}"#,
        )
        .unwrap();
        assert!(AccesInclusion::new(d).accompagnant());
        let vide: MesAccesInclusionDto = serde_json::from_str("{}").unwrap();
        assert!(!AccesInclusion::new(vide).a_une_entree());
    }
}
