//! Publications de l'établissement (socle 17, lot AN1a) : annonces, actualités, lettres, notes de service…
//!
//! Règles pures, sans base : natures, états, public visé, critères d'audience typés (jamais de JSON), bornes de
//! longueur **en caractères**, texte sans balisage, empreinte d'une version. La persistance, les droits et la
//! résolution de l'audience sont dans `ent-db` (`publications.rs`).
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Refus métier lisible (message affichable tel quel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationRefus(pub &'static str);

impl std::fmt::Display for PublicationRefus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

pub const TITRE_MAX: usize = 120;
pub const CHAPEAU_MAX: usize = 300;
pub const CORPS_MAX: usize = 8000;
pub const JUSTIFICATION_MAX: usize = 300;
pub const MOTIF_MAX: usize = 300;
pub const CRITERES_MAX: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NaturePublication {
    Annonce,
    Actualite,
    Lettre,
    Campagne,
    AvisOrganisation,
    NoteService,
    Representants,
    Partenaire,
}

impl NaturePublication {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Annonce => "annonce",
            Self::Actualite => "actualite",
            Self::Lettre => "lettre",
            Self::Campagne => "campagne",
            Self::AvisOrganisation => "avis_organisation",
            Self::NoteService => "note_service",
            Self::Representants => "representants",
            Self::Partenaire => "partenaire",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "annonce" => Self::Annonce,
            "actualite" => Self::Actualite,
            "lettre" => Self::Lettre,
            "campagne" => Self::Campagne,
            "avis_organisation" => Self::AvisOrganisation,
            "note_service" => Self::NoteService,
            "representants" => Self::Representants,
            "partenaire" => Self::Partenaire,
            _ => return None,
        })
    }

    /// Trame par défaut de la nature (catalogue `ent_pub_trame`).
    pub fn trame_par_defaut(self) -> &'static str {
        match self {
            Self::Annonce => "annonce_simple",
            Self::Actualite => "actualite_standard",
            Self::Lettre => "lettre_standard",
            Self::Campagne => "campagne_standard",
            Self::AvisOrganisation => "avis_organisation",
            Self::NoteService => "note_service",
            Self::Representants => "representants",
            Self::Partenaire => "partenaire",
        }
    }

    /// Natures ouvertes : représentants et partenaires (AN8) arrivent avec leurs règles propres.
    pub fn ouverte_an1a(self) -> bool {
        matches!(
            self,
            Self::Annonce
                | Self::Actualite
                | Self::Lettre
                | Self::Campagne
                | Self::AvisOrganisation
                | Self::NoteService
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatutPublication {
    Brouillon,
    Soumise,
    Validee,
    Renvoyee,
    Programmee,
    Publiee,
    Expiree,
    Retiree,
    Archivee,
}

impl StatutPublication {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Brouillon => "brouillon",
            Self::Soumise => "soumise",
            Self::Validee => "validee",
            Self::Renvoyee => "renvoyee",
            Self::Programmee => "programmee",
            Self::Publiee => "publiee",
            Self::Expiree => "expiree",
            Self::Retiree => "retiree",
            Self::Archivee => "archivee",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "brouillon" => Self::Brouillon,
            "soumise" => Self::Soumise,
            "validee" => Self::Validee,
            "renvoyee" => Self::Renvoyee,
            "programmee" => Self::Programmee,
            "publiee" => Self::Publiee,
            "expiree" => Self::Expiree,
            "retiree" => Self::Retiree,
            "archivee" => Self::Archivee,
            _ => return None,
        })
    }

    /// Transitions permises (§9.1). Une correction ne change pas l'état (nouvelle version, AN2a) ; `archivee` vient
    /// avec la conservation (AN13).
    pub fn peut_passer_a(self, cible: Self) -> bool {
        use StatutPublication::*;
        matches!(
            (self, cible),
            (Brouillon, Publiee)
                | (Brouillon, Soumise)
                | (Brouillon, Programmee)
                | (Soumise, Validee)
                | (Soumise, Renvoyee)
                | (Renvoyee, Soumise)
                | (Validee, Publiee)
                | (Validee, Programmee)
                | (Programmee, Publiee)
                | (Programmee, Brouillon)
                | (Programmee, Validee)
                | (Publiee, Expiree)
                | (Brouillon, Retiree)
                | (Soumise, Retiree)
                | (Validee, Retiree)
                | (Renvoyee, Retiree)
                | (Programmee, Retiree)
                | (Publiee, Retiree)
        )
    }

    /// Le texte et l'audience se modifient encore (avant toute validation ou diffusion).
    pub fn modifiable(self) -> bool {
        matches!(self, Self::Brouillon | Self::Renvoyee)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicVise {
    Responsables,
    Eleves,
    ResponsablesEtEleves,
    Personnels,
}

impl PublicVise {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Responsables => "responsables",
            Self::Eleves => "eleves",
            Self::ResponsablesEtEleves => "responsables_et_eleves",
            Self::Personnels => "personnels",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "responsables" => Self::Responsables,
            "eleves" => Self::Eleves,
            "responsables_et_eleves" => Self::ResponsablesEtEleves,
            "personnels" => Self::Personnels,
            _ => return None,
        })
    }

    pub fn touche_responsables(self) -> bool {
        matches!(self, Self::Responsables | Self::ResponsablesEtEleves)
    }

    pub fn touche_eleves(self) -> bool {
        matches!(self, Self::Eleves | Self::ResponsablesEtEleves)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Importance {
    Normale,
    Importante,
}

impl Importance {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normale => "normale",
            Self::Importante => "importante",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "normale" => Some(Self::Normale),
            "importante" => Some(Self::Importante),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensCritere {
    Inclure,
    Exclure,
}

impl SensCritere {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inclure => "inclure",
            Self::Exclure => "exclure",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "inclure" => Some(Self::Inclure),
            "exclure" => Some(Self::Exclure),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeCritere {
    Etablissement,
    Niveau,
    Classe,
    Groupe,
    DemiPensionnaires,
    Internes,
    Externes,
    // Publics de profil, réservés aux publications aux personnels.
    Enseignants,
    VieScolaire,
    Administratifs,
    Direction,
    Sante,
    AutresPersonnels,
    // Personnels désignés par une mission ou une équipe du socle 6 (avec cible).
    Mission,
    Equipe,
}

impl TypeCritere {
    /// Mission ou équipe : des personnels, désignés par une cible.
    pub fn est_cible_personnel(self) -> bool {
        matches!(self, Self::Mission | Self::Equipe)
    }

    /// Publics de profil : n'ont de sens que pour les personnels.
    pub fn est_profil_personnel(self) -> bool {
        matches!(
            self,
            Self::Enseignants
                | Self::VieScolaire
                | Self::Administratifs
                | Self::Direction
                | Self::Sante
                | Self::AutresPersonnels
        )
    }

    /// Le profil de compte (`ent_membership.role`) appartient-il à ce public ?
    pub fn couvre_profil(self, role: &str) -> bool {
        match self {
            Self::Etablissement => !matches!(role, "parent" | "eleve"),
            Self::Enseignants => role == "prof",
            Self::VieScolaire => role == "cpe",
            Self::Administratifs => matches!(role, "administratif" | "compta" | "accueil"),
            Self::Direction => matches!(role, "direction" | "admin"),
            Self::Sante => matches!(role, "infirmerie" | "psy"),
            Self::AutresPersonnels => role == "personnel",
            _ => false,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Etablissement => "etablissement",
            Self::Niveau => "niveau",
            Self::Classe => "classe",
            Self::Groupe => "groupe",
            Self::DemiPensionnaires => "demi_pensionnaires",
            Self::Internes => "internes",
            Self::Externes => "externes",
            Self::Enseignants => "enseignants",
            Self::VieScolaire => "vie_scolaire",
            Self::Administratifs => "administratifs",
            Self::Direction => "direction",
            Self::Sante => "sante",
            Self::AutresPersonnels => "autres_personnels",
            Self::Mission => "mission",
            Self::Equipe => "equipe",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "etablissement" => Some(Self::Etablissement),
            "niveau" => Some(Self::Niveau),
            "classe" => Some(Self::Classe),
            "groupe" => Some(Self::Groupe),
            "demi_pensionnaires" => Some(Self::DemiPensionnaires),
            "internes" => Some(Self::Internes),
            "externes" => Some(Self::Externes),
            "enseignants" => Some(Self::Enseignants),
            "vie_scolaire" => Some(Self::VieScolaire),
            "administratifs" => Some(Self::Administratifs),
            "direction" => Some(Self::Direction),
            "sante" => Some(Self::Sante),
            "autres_personnels" => Some(Self::AutresPersonnels),
            "mission" => Some(Self::Mission),
            "equipe" => Some(Self::Equipe),
            _ => None,
        }
    }
}

/// Un critère d'audience : inclure ou exclure l'établissement entier, un niveau, une classe ou un groupe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CritereAudience {
    pub sens: SensCritere,
    #[serde(rename = "type")]
    pub type_: TypeCritere,
    /// Identifiant du niveau, de la classe ou du groupe ; absent pour l'établissement entier.
    #[serde(default)]
    pub cible_id: Option<Uuid>,
}

/// Aux personnels : « l'établissement » (tout le personnel) ou des profils. Aux familles et aux élèves : jamais de profil.
pub fn criteres_du_public(
    criteres: &[CritereAudience],
    public: PublicVise,
) -> Result<(), PublicationRefus> {
    for c in criteres {
        let ok = if public == PublicVise::Personnels {
            c.type_ == TypeCritere::Etablissement
                || c.type_.est_profil_personnel()
                || c.type_.est_cible_personnel()
        } else {
            !c.type_.est_profil_personnel() && !c.type_.est_cible_personnel()
        };
        if !ok {
            return Err(PublicationRefus(
                "ces destinataires ne correspondent pas au public visé",
            ));
        }
    }
    Ok(())
}

/// Vérifie la forme des critères (sans base) : au moins une inclusion, pas de doublon, la cible attendue.
pub fn valider_criteres(criteres: &[CritereAudience]) -> Result<(), PublicationRefus> {
    if criteres.is_empty() || !criteres.iter().any(|c| c.sens == SensCritere::Inclure) {
        return Err(PublicationRefus(
            "au moins un critère d'inclusion est nécessaire",
        ));
    }
    if criteres.len() > CRITERES_MAX {
        return Err(PublicationRefus("trop de critères"));
    }
    for c in criteres {
        if c.type_.est_profil_personnel() {
            if c.cible_id.is_some() {
                return Err(PublicationRefus("ce critère n'a pas de cible"));
            }
            continue;
        }
        match (c.type_, c.cible_id) {
            (
                TypeCritere::Etablissement
                | TypeCritere::DemiPensionnaires
                | TypeCritere::Internes
                | TypeCritere::Externes,
                None,
            ) => {}
            (
                TypeCritere::DemiPensionnaires | TypeCritere::Internes | TypeCritere::Externes,
                Some(_),
            ) => return Err(PublicationRefus("ce critère n'a pas de cible")),
            (TypeCritere::Etablissement, Some(_)) => {
                return Err(PublicationRefus("l'établissement entier n'a pas de cible"))
            }
            (_, None) => return Err(PublicationRefus("ce critère exige une cible")),
            (_, Some(id)) if id.is_nil() => return Err(PublicationRefus("cible invalide")),
            _ => {}
        }
    }
    for (i, a) in criteres.iter().enumerate() {
        if criteres[i + 1..].iter().any(|b| b == a) {
            return Err(PublicationRefus("critère en double"));
        }
    }
    Ok(())
}

/// Texte d'une publication : nettoyé (espaces, caractères de contrôle) et **sans balisage** (`<balise>`).
pub fn assainir_texte(brut: &str, multiligne: bool) -> Result<String, PublicationRefus> {
    let mut propre = String::with_capacity(brut.len());
    for c in brut.chars() {
        match c {
            '\n' | '\r' if multiligne => propre.push('\n'),
            '\t' => propre.push(' '),
            c if c.is_control() => {}
            c => propre.push(c),
        }
    }
    let propre = propre.trim().to_string();
    let mut chars = propre.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            if let Some(n) = chars.peek() {
                if n.is_ascii_alphabetic() || *n == '/' || *n == '!' || *n == '?' {
                    return Err(PublicationRefus(
                        "le texte ne peut pas contenir de balisage HTML",
                    ));
                }
            }
        }
    }
    Ok(propre)
}

/// Empreinte SHA-256 d'une version : titre, chapeau et corps encodés avec leur longueur (pas de collage ambigu).
pub fn empreinte_version(titre: &str, chapeau: Option<&str>, corps: &str) -> String {
    let mut h = Sha256::new();
    for part in [titre, chapeau.unwrap_or(""), corps] {
        h.update((part.len() as u64).to_be_bytes());
        h.update(part.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Empreinte de ce qui partira : version + critères + destinataires résolus (confirmation sans surprise).
pub fn empreinte_diffusion(
    empreinte_version: &str,
    criteres: &[CritereAudience],
    destinataires: &[(Uuid, Option<Uuid>)],
) -> String {
    let mut crit: Vec<String> = criteres
        .iter()
        .map(|c| {
            format!(
                "{}:{}:{}",
                c.sens.as_str(),
                c.type_.as_str(),
                c.cible_id.map(|i| i.to_string()).unwrap_or_default()
            )
        })
        .collect();
    crit.sort();
    let mut dest: Vec<String> = destinataires
        .iter()
        .map(|(u, e)| format!("{u}:{}", e.map(|i| i.to_string()).unwrap_or_default()))
        .collect();
    dest.sort();
    let mut h = Sha256::new();
    h.update(empreinte_version.as_bytes());
    h.update(b"|");
    h.update(crit.join(";").as_bytes());
    h.update(b"|");
    h.update(dest.join(";").as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone)]
pub struct CreerPublication {
    pub etablissement_id: Uuid,
    pub auteur_user_id: Uuid,
    pub nature: String,
    pub rubrique_code: Option<String>,
    pub titre: String,
    pub chapeau: Option<String>,
    pub corps: String,
    pub public_vise: String,
    pub importance: String,
    pub justification_importance: Option<String>,
    pub criteres: Vec<CritereAudience>,
}

/// Brouillon planifié : valeurs validées, prêtes à écrire.
#[derive(Debug, Clone)]
pub struct PublicationPlanifiee {
    pub id: Uuid,
    pub nature: NaturePublication,
    pub rubrique_code: Option<String>,
    pub trame_code: &'static str,
    pub titre: String,
    pub chapeau: Option<String>,
    pub corps: String,
    pub empreinte: String,
    pub public_vise: PublicVise,
    pub importance: Importance,
    pub justification_importance: Option<String>,
    pub criteres: Vec<CritereAudience>,
    pub cree_le: DateTime<Utc>,
}

/// Contenu d'une version (titre, chapeau, corps) validé.
pub fn plan_contenu(
    titre: &str,
    chapeau: Option<&str>,
    corps: &str,
) -> Result<(String, Option<String>, String), PublicationRefus> {
    let titre = assainir_texte(titre, false)?;
    let corps = assainir_texte(corps, true)?;
    let chapeau = match chapeau {
        Some(c) => Some(assainir_texte(c, false)?).filter(|c| !c.is_empty()),
        None => None,
    };
    if titre.is_empty() || titre.chars().count() > TITRE_MAX {
        return Err(PublicationRefus("titre : 1 à 120 caractères"));
    }
    if corps.is_empty() || corps.chars().count() > CORPS_MAX {
        return Err(PublicationRefus("texte : 1 à 8 000 caractères"));
    }
    if chapeau
        .as_ref()
        .is_some_and(|c| c.chars().count() > CHAPEAU_MAX)
    {
        return Err(PublicationRefus("chapeau : 300 caractères au plus"));
    }
    Ok((titre, chapeau, corps))
}

pub fn plan_creer_publication(
    cmd: CreerPublication,
) -> Result<PublicationPlanifiee, PublicationRefus> {
    if cmd.etablissement_id.is_nil() || cmd.auteur_user_id.is_nil() {
        return Err(PublicationRefus("établissement ou auteur manquant"));
    }
    let nature =
        NaturePublication::parse(&cmd.nature).ok_or(PublicationRefus("nature inconnue"))?;
    if !nature.ouverte_an1a() {
        return Err(PublicationRefus(
            "cette nature de publication n'est pas encore ouverte",
        ));
    }
    let public_vise =
        PublicVise::parse(&cmd.public_vise).ok_or(PublicationRefus("public inconnu"))?;
    if nature == NaturePublication::NoteService && public_vise != PublicVise::Personnels {
        return Err(PublicationRefus(
            "une note de service s'adresse aux personnels",
        ));
    }
    if public_vise == PublicVise::Personnels
        && !matches!(
            nature,
            NaturePublication::NoteService | NaturePublication::Annonce
        )
    {
        return Err(PublicationRefus(
            "aux personnels : une note de service ou une annonce",
        ));
    }
    let importance =
        Importance::parse(&cmd.importance).ok_or(PublicationRefus("importance inconnue"))?;
    let justification = match (importance, cmd.justification_importance) {
        (Importance::Normale, _) => None,
        (Importance::Importante, Some(j)) => {
            let j = assainir_texte(&j, false)?;
            if j.is_empty() || j.chars().count() > JUSTIFICATION_MAX {
                return Err(PublicationRefus(
                    "justification de l'importance : 1 à 300 caractères",
                ));
            }
            Some(j)
        }
        (Importance::Importante, None) => {
            return Err(PublicationRefus(
                "une publication importante se justifie en une phrase",
            ))
        }
    };
    valider_criteres(&cmd.criteres)?;
    criteres_du_public(&cmd.criteres, public_vise)?;
    let (titre, chapeau, corps) = plan_contenu(&cmd.titre, cmd.chapeau.as_deref(), &cmd.corps)?;
    let empreinte = empreinte_version(&titre, chapeau.as_deref(), &corps);
    Ok(PublicationPlanifiee {
        id: Uuid::new_v4(),
        nature,
        rubrique_code: cmd
            .rubrique_code
            .map(|c| c.trim().to_ascii_lowercase())
            .filter(|c| !c.is_empty()),
        trame_code: nature.trame_par_defaut(),
        titre,
        chapeau,
        corps,
        empreinte,
        public_vise,
        importance,
        justification_importance: justification,
        criteres: cmd.criteres,
        cree_le: Utc::now(),
    })
}

/// Seuil de validation par défaut (S17-01) : au-delà de ce nombre de personnes, ou pour l'établissement entier,
/// la publication passe par un second regard.
pub const SEUIL_VALIDATION: usize = 200;
/// Variation d'audience (en pour cent) au-delà de laquelle une publication programmée attend une reconfirmation.
pub const VARIATION_RECONFIRMATION_POUR_CENT: usize = 5;
/// Une épingle dure 30 jours au plus ; au plus deux publications épinglées par destinataire.
pub const EPINGLE_JOURS_MAX: i64 = 30;
pub const EPINGLES_MAX: i64 = 2;
/// Programmation : au plus un an à l'avance, au moins cinq minutes (le temps d'annuler).
pub const PROGRAMMATION_MIN_MINUTES: i64 = 5;
pub const PROGRAMMATION_MAX_JOURS: i64 = 366;

/// Faut-il un second regard ? Établissement entier visé, ou plus de `SEUIL_VALIDATION` personnes touchées.
pub fn validation_requise(criteres: &[CritereAudience], nb_destinataires: usize) -> bool {
    validation_requise_au_dela(criteres, nb_destinataires, SEUIL_VALIDATION)
}

/// Même règle avec le seuil réglé par l'établissement. Un seuil nul ne garde que la règle « établissement entier ».
pub fn validation_requise_au_dela(
    criteres: &[CritereAudience],
    nb_destinataires: usize,
    seuil: usize,
) -> bool {
    criteres
        .iter()
        .any(|c| c.sens == SensCritere::Inclure && c.type_ == TypeCritere::Etablissement)
        || (seuil > 0 && nb_destinataires > seuil)
}

/// L'audience a-t-elle varié de plus de 5 % depuis la confirmation ? (Un effectif confirmé nul varie toujours.)
pub fn variation_depasse(prevu: usize, actuel: usize) -> bool {
    if prevu == 0 {
        return actuel != 0;
    }
    prevu.abs_diff(actuel) * 100 > prevu * VARIATION_RECONFIRMATION_POUR_CENT
}

/// Heure de programmation admissible.
pub fn plan_programmation(
    maintenant: DateTime<Utc>,
    quand: DateTime<Utc>,
) -> Result<DateTime<Utc>, PublicationRefus> {
    if quand < maintenant + chrono::Duration::minutes(PROGRAMMATION_MIN_MINUTES) {
        return Err(PublicationRefus(
            "la programmation doit être dans plus de cinq minutes",
        ));
    }
    if quand > maintenant + chrono::Duration::days(PROGRAMMATION_MAX_JOURS) {
        return Err(PublicationRefus("la programmation ne dépasse pas un an"));
    }
    Ok(quand)
}

/// Fin d'épingle : aujourd'hui au plus tôt, 30 jours au plus tard.
pub fn plan_epingle(
    aujourdhui: chrono::NaiveDate,
    jusqu_au: chrono::NaiveDate,
) -> Result<chrono::NaiveDate, PublicationRefus> {
    if jusqu_au < aujourdhui {
        return Err(PublicationRefus("la fin d'épingle est passée"));
    }
    if jusqu_au > aujourdhui + chrono::Duration::days(EPINGLE_JOURS_MAX) {
        return Err(PublicationRefus("une épingle dure 30 jours au plus"));
    }
    Ok(jusqu_au)
}

/// Fin d'affichage : pas dans le passé, au plus dans deux ans.
pub fn plan_affichage(
    aujourdhui: chrono::NaiveDate,
    jusqu_au: chrono::NaiveDate,
) -> Result<chrono::NaiveDate, PublicationRefus> {
    if jusqu_au < aujourdhui {
        return Err(PublicationRefus("la fin d'affichage est passée"));
    }
    if jusqu_au > aujourdhui + chrono::Duration::days(731) {
        return Err(PublicationRefus("l'affichage ne dépasse pas deux ans"));
    }
    Ok(jusqu_au)
}

/// Une correction après publication : de forme (rien n'est renvoyé) ou de fond (les lecteurs et notifiés sont prévenus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeCorrection {
    Forme,
    Fond,
}

impl TypeCorrection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Forme => "forme",
            Self::Fond => "fond",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "forme" => Some(Self::Forme),
            "fond" => Some(Self::Fond),
            _ => None,
        }
    }
}

/// Motif d'un retrait, d'un renvoi ou d'une correction : 1 à 300 caractères, sans balisage.
pub fn plan_motif(brut: &str) -> Result<String, PublicationRefus> {
    let m = assainir_texte(brut, false)?;
    if m.is_empty() || m.chars().count() > MOTIF_MAX {
        return Err(PublicationRefus("motif : 1 à 300 caractères"));
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd() -> CreerPublication {
        CreerPublication {
            etablissement_id: Uuid::from_u128(1),
            auteur_user_id: Uuid::from_u128(2),
            nature: "annonce".into(),
            rubrique_code: None,
            titre: "Sortie au musée".into(),
            chapeau: Some("Jeudi 12 mars".into()),
            corps: "Rendez-vous à 8 h devant le portail.".into(),
            public_vise: "responsables".into(),
            importance: "normale".into(),
            justification_importance: None,
            criteres: vec![CritereAudience {
                sens: SensCritere::Inclure,
                type_: TypeCritere::Etablissement,
                cible_id: None,
            }],
        }
    }

    #[test]
    fn creation_valide_et_empreinte_stable() {
        let a = plan_creer_publication(cmd()).unwrap();
        let b = plan_creer_publication(cmd()).unwrap();
        assert_eq!(a.empreinte, b.empreinte);
        assert_eq!(a.empreinte.len(), 64);
        assert_eq!(a.trame_code, "annonce_simple");
    }

    #[test]
    fn longueurs_en_caracteres_et_sans_balisage() {
        let mut c = cmd();
        c.titre = "é".repeat(120);
        assert!(plan_creer_publication(c).is_ok());
        let mut c = cmd();
        c.titre = "é".repeat(121);
        assert!(plan_creer_publication(c).is_err());
        let mut c = cmd();
        c.corps = "Bonjour <script>alert(1)</script>".into();
        assert!(plan_creer_publication(c).is_err());
        let mut c = cmd();
        c.corps = "3 < 5 et 7 > 2".into();
        assert!(
            plan_creer_publication(c).is_ok(),
            "une comparaison n'est pas du balisage"
        );
    }

    #[test]
    fn importance_se_justifie_et_criteres_bien_formes() {
        let mut c = cmd();
        c.importance = "importante".into();
        assert!(plan_creer_publication(c.clone()).is_err());
        c.justification_importance = Some("Changement d'horaire demain".into());
        assert!(plan_creer_publication(c).is_ok());
        let seul_exclure = vec![CritereAudience {
            sens: SensCritere::Exclure,
            type_: TypeCritere::Etablissement,
            cible_id: None,
        }];
        assert!(valider_criteres(&seul_exclure).is_err());
        let sans_cible = vec![CritereAudience {
            sens: SensCritere::Inclure,
            type_: TypeCritere::Classe,
            cible_id: None,
        }];
        assert!(valider_criteres(&sans_cible).is_err());
        let doublon = vec![
            CritereAudience {
                sens: SensCritere::Inclure,
                type_: TypeCritere::Niveau,
                cible_id: Some(Uuid::from_u128(9)),
            },
            CritereAudience {
                sens: SensCritere::Inclure,
                type_: TypeCritere::Niveau,
                cible_id: Some(Uuid::from_u128(9)),
            },
        ];
        assert!(valider_criteres(&doublon).is_err());
    }

    #[test]
    fn natures_et_publics_non_ouverts_refuses() {
        for nature in ["representants", "partenaire"] {
            let mut c = cmd();
            c.nature = nature.into();
            assert!(plan_creer_publication(c).is_err(), "{nature}");
        }
        // Une note de service ne va qu'aux personnels, et un profil du personnel ne désigne jamais des familles.
        let mut c = cmd();
        c.nature = "note_service".into();
        assert!(plan_creer_publication(c).is_err());
        let mut c = cmd();
        c.public_vise = "personnels".into();
        c.criteres = vec![CritereAudience {
            sens: SensCritere::Inclure,
            type_: TypeCritere::Enseignants,
            cible_id: None,
        }];
        assert!(plan_creer_publication(c.clone()).is_ok());
        c.public_vise = "responsables".into();
        assert!(plan_creer_publication(c).is_err());
    }

    #[test]
    fn transitions_du_cycle() {
        use StatutPublication::*;
        assert!(Brouillon.peut_passer_a(Publiee));
        assert!(Publiee.peut_passer_a(Retiree));
        assert!(!Retiree.peut_passer_a(Publiee));
        assert!(!Publiee.peut_passer_a(Brouillon));
        // validation : soumise → validée | renvoyée ; renvoyée se corrige et se resoumet ; jamais de validation directe
        assert!(
            Brouillon.peut_passer_a(Soumise)
                && Soumise.peut_passer_a(Validee)
                && Soumise.peut_passer_a(Renvoyee)
        );
        assert!(Renvoyee.peut_passer_a(Soumise) && Validee.peut_passer_a(Publiee));
        assert!(
            !Brouillon.peut_passer_a(Validee)
                && !Renvoyee.peut_passer_a(Validee)
                && !Renvoyee.peut_passer_a(Publiee)
        );
        assert!(
            !Soumise.peut_passer_a(Publiee),
            "une soumise ne se publie pas sans validation"
        );
        // programmation, expiration, retrait
        assert!(
            Validee.peut_passer_a(Programmee)
                && Programmee.peut_passer_a(Publiee)
                && Programmee.peut_passer_a(Retiree)
        );
        assert!(
            Publiee.peut_passer_a(Expiree)
                && !Expiree.peut_passer_a(Publiee)
                && !Expiree.peut_passer_a(Retiree)
        );
        assert!(!Retiree.peut_passer_a(Brouillon) && !Expiree.peut_passer_a(Brouillon));
        assert!(Brouillon.modifiable() && Renvoyee.modifiable());
        assert!(
            !Soumise.modifiable()
                && !Validee.modifiable()
                && !Programmee.modifiable()
                && !Publiee.modifiable()
        );
    }

    #[test]
    fn validation_requise_pour_l_etablissement_ou_au_dela_du_seuil() {
        let etab = vec![CritereAudience {
            sens: SensCritere::Inclure,
            type_: TypeCritere::Etablissement,
            cible_id: None,
        }];
        let classe = vec![CritereAudience {
            sens: SensCritere::Inclure,
            type_: TypeCritere::Classe,
            cible_id: Some(Uuid::from_u128(3)),
        }];
        let exclure_etab = vec![
            CritereAudience {
                sens: SensCritere::Inclure,
                type_: TypeCritere::Classe,
                cible_id: Some(Uuid::from_u128(3)),
            },
            CritereAudience {
                sens: SensCritere::Exclure,
                type_: TypeCritere::Etablissement,
                cible_id: None,
            },
        ];
        assert!(validation_requise(&etab, 3));
        assert!(!validation_requise(&classe, SEUIL_VALIDATION));
        assert!(validation_requise(&classe, SEUIL_VALIDATION + 1));
        assert!(
            !validation_requise(&exclure_etab, 10),
            "exclure l'établissement n'est pas le viser"
        );
    }

    #[test]
    fn variation_de_cinq_pour_cent() {
        assert!(!variation_depasse(100, 100));
        assert!(!variation_depasse(100, 105), "5 % pile : pas au-delà");
        assert!(variation_depasse(100, 106));
        assert!(variation_depasse(100, 94));
        assert!(!variation_depasse(100, 95));
        assert!(variation_depasse(10, 0), "audience devenue vide");
        assert!(variation_depasse(0, 1));
        assert!(!variation_depasse(0, 0));
    }

    #[test]
    fn programmation_epingle_affichage_bornes() {
        let now = Utc::now();
        assert!(plan_programmation(now, now + chrono::Duration::minutes(4)).is_err());
        assert!(plan_programmation(now, now + chrono::Duration::minutes(6)).is_ok());
        assert!(plan_programmation(now, now + chrono::Duration::days(400)).is_err());
        let j = now.date_naive();
        assert!(plan_epingle(j, j).is_ok());
        assert!(plan_epingle(j, j + chrono::Duration::days(30)).is_ok());
        assert!(plan_epingle(j, j + chrono::Duration::days(31)).is_err());
        assert!(plan_epingle(j, j - chrono::Duration::days(1)).is_err());
        assert!(plan_affichage(j, j + chrono::Duration::days(731)).is_ok());
        assert!(plan_affichage(j, j + chrono::Duration::days(732)).is_err());
        assert!(plan_affichage(j, j - chrono::Duration::days(1)).is_err());
        assert!(
            plan_motif("  ").is_err()
                && plan_motif(&"x".repeat(301)).is_err()
                && plan_motif("Erreur de date").is_ok()
        );
        assert_eq!(TypeCorrection::parse("fond"), Some(TypeCorrection::Fond));
        assert_eq!(TypeCorrection::parse("autre"), None);
    }

    #[test]
    fn empreinte_diffusion_depend_des_destinataires() {
        let crit = valider_criteres(&cmd().criteres)
            .map(|_| cmd().criteres)
            .unwrap();
        let u = Uuid::from_u128(5);
        let a = empreinte_diffusion("x", &crit, &[(u, None)]);
        let b = empreinte_diffusion("x", &crit, &[(u, None), (Uuid::from_u128(6), None)]);
        assert_ne!(a, b);
        assert_eq!(a, empreinte_diffusion("x", &crit, &[(u, None)]));
    }
}
