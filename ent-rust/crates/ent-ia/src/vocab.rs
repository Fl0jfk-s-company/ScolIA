//! Vocabulaire fermé du cœur IA. Les codes sont ceux des `CHECK` de la migration 2600 (profils, classes, niveaux).

/// Une capacité se lit (sans effet de bord) ou se commande (effet métier, jamais depuis le modèle : elle se prépare puis se confirme).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    Lecture,
    Commande,
}

/// Classes de sensibilité (IA_COEUR §7.2). L'ordre sert aux comparaisons : `C0 < C1 < C2 < C3 < C4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sensibilite {
    /// Public, structurel (classes, matières, calendrier).
    C0,
    /// Scolaire courant (pseudonymisé, dans la portée).
    C1,
    /// Personnel (état civil, finances, discipline, textes libres) : pseudonymisé, annoncé.
    C2,
    /// Particulier (art. 9 RGPD : santé, psychologue, social) : exclu par défaut.
    C3,
    /// Secret : jamais.
    C4,
}

impl Sensibilite {
    pub fn code(self) -> &'static str {
        match self {
            Self::C0 => "C0",
            Self::C1 => "C1",
            Self::C2 => "C2",
            Self::C3 => "C3",
            Self::C4 => "C4",
        }
    }
}

/// Niveau de confirmation d'une commande (cœur §6.2). `N0` n'existe pas ici : une commande écrit toujours quelque chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NiveauConfirmation {
    /// Confirmation simple (écriture interne réversible sur un objet).
    N1,
    /// Confirmation détaillée, élément par élément (touche un ou plusieurs élèves, une donnée suivie).
    N2,
    /// Confirmation renforcée avec ré-authentification récente (envoi, sanction, export nominatif, facturation).
    N3,
}

impl NiveauConfirmation {
    pub fn code(self) -> &'static str {
        match self {
            Self::N1 => "N1",
            Self::N2 => "N2",
            Self::N3 => "N3",
        }
    }

    pub fn depuis(code: &str) -> Option<Self> {
        match code {
            "N1" => Some(Self::N1),
            "N2" => Some(Self::N2),
            "N3" => Some(Self::N3),
            _ => None,
        }
    }

    /// Niveau effectivement exigé : l'établissement peut **monter** le niveau fixé par le socle, jamais le descendre (cœur §6.2).
    pub fn avec_plancher(self, plancher: Option<Self>) -> Self {
        match plancher {
            Some(p) if p > self => p,
            _ => self,
        }
    }
}

/// Réversibilité d'une commande, déclarée par le socle propriétaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reversibilite {
    Annulable,
    Corrigeable,
    Irreversible,
}

/// À quoi s'applique une capacité.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PorteeCible {
    Eleve,
    Classe,
    Etablissement,
    /// La personne elle-même (ses brouillons, ses préférences).
    Moi,
}

/// Profil d'usage de l'IA (une personne a une casquette active, jamais deux à la fois).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profil {
    Personnel,
    Responsable,
    EleveMajeur,
    EleveMineur,
}

impl Profil {
    pub const TOUS: [Profil; 4] = [
        Self::Personnel,
        Self::Responsable,
        Self::EleveMajeur,
        Self::EleveMineur,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Personnel => "personnel",
            Self::Responsable => "responsable",
            Self::EleveMajeur => "eleve_majeur",
            Self::EleveMineur => "eleve_mineur",
        }
    }

    pub fn depuis(code: &str) -> Option<Self> {
        Self::TOUS.into_iter().find(|p| p.code() == code)
    }
}

/// Classe de traitement d'une tâche (cœur §10.3) : ce qu'elle peut recevoir et d'où vient le calcul.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClasseTraitement {
    /// Aucun modèle externe : règles, recherche lexicale, petit modèle auto-hébergé.
    Local,
    /// Fournisseur UE contractualisé : C0–C1, C2 pseudonymisé.
    Standard,
    /// Fournisseur auto-hébergé ou qualifié : ajoute C3 (si `ia.donnees_sensibles`). Désactivée tant qu'aucun n'est contractualisé.
    Sensible,
}

impl ClasseTraitement {
    pub fn code(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Standard => "standard",
            Self::Sensible => "sensible",
        }
    }

    /// Sensibilité maximale admise par la classe. C4 n'est admis nulle part.
    pub fn sensibilite_max(self) -> Sensibilite {
        match self {
            Self::Local | Self::Standard => Sensibilite::C2,
            Self::Sensible => Sensibilite::C3,
        }
    }

    pub fn admet(self, s: Sensibilite) -> bool {
        s <= self.sensibilite_max()
    }
}

/// Liste blanche **du code** des fournisseurs de modèle (conception 30 §26.1). Décision de Florian (2026-12-11, Q-IA2) : **Mistral, en
/// direct via son API**, géré par lui ; l'établissement ne choisit pas son fournisseur. Un autre fournisseur s'ajoute ici, en revue,
/// jamais par un réglage. La clé reste un secret d'exploitation (jamais en base, jamais côté navigateur).
pub const FOURNISSEURS_AUTORISES: &[&str] = &["mistral"];

pub fn fournisseur_autorise(code: &str) -> bool {
    FOURNISSEURS_AUTORISES.contains(&code)
}
