//! Logique d'écran pure des inscriptions (S2-3) : libellés, étapes du parcours famille,
//! contrôles de confort du formulaire (le serveur reste l'autorité), lecture du jeton
//! d'invitation dans l'adresse. Aucun appel réseau, aucune dépendance Leptos.

use ent_web_api::types_inscriptions::{
    ChoixEleve, ChoixFoyer, ChoixPersonne, CorrespondancesDto, DossierDto, DossierResumeDto,
    EleveFormulaireDto, FormulaireCampagneDto, NiveauCampagneDto, PersonneCandidateDto,
    PieceCampagneDto, PieceDossierDto, PreinscriptionBody, ProfilDto, ReglesCampagneDto,
    ReserveResponsableDto, ResolutionResponsable, ResponsableCorrespondancesDto,
    ResponsableFormulaireDto, ValidationBody,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Étapes du parcours famille. Rien n'est affiché avant `Espace` (e-mail vérifié).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Etape {
    Email,
    Code { demande_id: Uuid },
    Espace,
    Formulaire { campagne_id: Uuid },
    Dossier { id: Uuid },
}

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "brouillon" => "À confirmer",
        "deposee" => "Déposé",
        "en_instruction" => "En cours d'instruction",
        "incomplet" => "Incomplet",
        "liste_attente" => "Liste d'attente",
        "admis" => "Admis",
        "refuse" => "Refusé",
        "validee" => "Inscription validée",
        "desistement" => "Départ annoncé",
        "attendue" => "Attendue",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "ouverte" => "Ouverte",
        "fermee" => "Fermée",
        _ => "Autre",
    }
}

pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "validee" | "admis" | "acceptee" | "ouverte" => TonEtat::Ok,
        "refuse" | "refusee" | "desistement" => TonEtat::Mal,
        "incomplet" | "liste_attente" | "attendue" => TonEtat::Avertissement,
        "deposee" | "en_instruction" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_nature(nature: &str) -> &'static str {
    if nature == "reinscription" {
        "Réinscription"
    } else {
        "Admission"
    }
}

pub fn libelle_regime(r: &str) -> &'static str {
    match r {
        "externe" => "Externe",
        "demi_pension" => "Demi-pensionnaire",
        "interne" => "Interne",
        _ => "Non précisé",
    }
}

pub const REGIMES: [&str; 3] = ["externe", "demi_pension", "interne"];

/// Capacité saisie : vide = sans limite.
pub fn capacite_saisie(texte: &str) -> Result<Option<i32>, String> {
    match texte.trim() {
        "" => Ok(None),
        t => match t.parse::<i32>() {
            Ok(n) if n >= 0 => Ok(Some(n)),
            _ => Err("La capacité est un nombre de places (ou vide).".into()),
        },
    }
}

/// « 30, dont 4 libres » ; un dépassement assumé se voit.
pub fn libelle_places(capacite: Option<i32>, disponibles: Option<i64>) -> String {
    match (capacite, disponibles) {
        (Some(c), Some(d)) if d < 0 => format!("{c}, dépassement de {}", -d),
        (Some(c), Some(d)) => format!("{c}, dont {d} libre(s)"),
        (Some(c), None) => c.to_string(),
        (None, _) => "Sans limite".into(),
    }
}

pub fn libelle_lien(lien: &str) -> &'static str {
    match lien {
        "mere" => "Mère",
        "pere" => "Père",
        "tuteur" => "Tuteur",
        _ => "Autre personne",
    }
}

/// Pièces obligatoires qui attendent encore une action de la famille.
pub fn pieces_a_fournir(pieces: &[PieceDossierDto]) -> Vec<&PieceDossierDto> {
    pieces
        .iter()
        .filter(|p| p.obligatoire && matches!(p.statut.as_str(), "attendue" | "refusee"))
        .collect()
}

/// La famille a déjà confirmé : le geste restant ne change que le régime.
pub fn deja_confirmee(statut: &str) -> bool {
    statut == "deposee"
}

pub fn peut(d: &DossierDto, action: &str) -> bool {
    d.actions.iter().any(|a| a == action)
}

/// Code à 6 chiffres saisi (espaces tolérés) ; `None` si le format est faux.
pub fn code_saisi(s: &str) -> Option<String> {
    let c: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    (c.len() == 6 && c.chars().all(|c| c.is_ascii_digit())).then_some(c)
}

/// Contrôle de confort d'une adresse (le serveur valide).
pub fn email_plausible(e: &str) -> bool {
    let e = e.trim();
    e.len() <= 254
        && e.split_once('@')
            .is_some_and(|(a, d)| !a.is_empty() && d.contains('.') && !d.ends_with('.'))
}

/// Champs saisis du formulaire de préinscription (valeurs brutes des champs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieFormulaire {
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub eleve_naissance: String,
    /// Établissement fréquenté cette année (facultatif).
    pub etablissement_origine: String,
    /// Commune de naissance (seulement si la campagne la demande).
    pub lieu_naissance: String,
    /// Filière choisie parmi celles du niveau (vide : aucune).
    pub filiere: String,
    pub niveau: String,
    pub regime: String,
    pub resp_nom: String,
    pub resp_prenom: String,
    pub resp_telephone: String,
    pub resp_adresse: String,
    pub resp_lien: String,
    /// Le déposant demande que son adresse soit protégée (jamais écrite en clair, ouverte à
    /// la direction seule).
    pub resp_adresse_protegee: bool,
    pub second: bool,
    pub second_nom: String,
    pub second_prenom: String,
    pub second_email: String,
    pub second_lien: String,
    pub second_meme_foyer: bool,
    /// Second parent à ne pas solliciter (décision de justice, mesure de protection…) : aucune
    /// invitation ni relance ne lui est adressée ; la direction confirme la mention.
    pub second_ne_pas_solliciter: bool,
    pub utiliser_mes_infos: bool,
    pub enregistrer_profil: bool,
}

fn opt(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// « Utiliser mes informations ? » oui : pré-remplissage modifiable avec le profil.
pub fn pre_remplir(s: &mut SaisieFormulaire, p: &ProfilDto) {
    if let Some(n) = &p.nom {
        s.resp_nom = n.clone();
    }
    if let Some(n) = &p.prenom {
        s.resp_prenom = n.clone();
    }
    if let Some(t) = &p.telephone {
        s.resp_telephone = t.clone();
    }
    if let Some(a) = &p.adresse {
        s.resp_adresse = a.clone();
    }
    s.utiliser_mes_infos = true;
}

/// Filières proposées au niveau choisi.
pub fn filieres_du_niveau(f: &FormulaireCampagneDto, niveau: &str) -> Vec<String> {
    if !f.filiere {
        return Vec::new();
    }
    f.parcours
        .iter()
        .filter(|p| p.niveau == niveau)
        .map(|p| p.code.clone())
        .collect()
}

/// La filière saisie, si elle vaut encore pour le niveau choisi (le niveau a pu changer depuis).
pub fn filiere_retenue(f: &FormulaireCampagneDto, niveau: &str, saisie: &str) -> String {
    if filieres_du_niveau(f, niveau).iter().any(|c| c == saisie) {
        saisie.to_string()
    } else {
        String::new()
    }
}

/// Minuscules sans accents, pour chercher un nom comme on le tape.
fn repli(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            autre => autre,
        })
        .collect()
}

/// Site (école, collège, lycée, supérieur) d'un niveau demandé, d'après son code.
pub fn site_du_niveau(niveau: &str) -> Option<&'static str> {
    let n = repli(niveau).replace([' ', '-', '_'], "");
    let debute = |p: &[&str]| p.iter().any(|p| n.starts_with(p));
    if n.is_empty() {
        None
    } else if debute(&["ps", "ms", "gs", "cp", "ce", "cm", "tps"]) && !debute(&["cpge"]) {
        Some("École")
    } else if debute(&["6e", "5e", "4e", "3e"]) {
        Some("Collège")
    } else if debute(&[
        "2nd", "2de", "1re", "1ere", "term", "tle", "seconde", "premiere",
    ]) {
        Some("Lycée")
    } else if debute(&["bts", "cpge"]) {
        Some("Supérieur")
    } else {
        None
    }
}

/// File des préinscriptions : tous les mots tapés (nom, prénom ou numéro de dossier), l'état et le site choisis (vide : tous).
pub fn filtrer_dossiers(
    dossiers: Vec<DossierResumeDto>,
    recherche: &str,
    statut: &str,
    site: &str,
) -> Vec<DossierResumeDto> {
    let mots: Vec<String> = repli(recherche)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    dossiers
        .into_iter()
        .filter(|d| statut.is_empty() || d.statut == statut)
        .filter(|d| {
            site.is_empty() || d.niveau_demande.as_deref().and_then(site_du_niveau) == Some(site)
        })
        .filter(|d| {
            let texte = repli(&format!(
                "{} {} {}",
                d.eleve_nom, d.eleve_prenom, d.reference
            ));
            mots.iter().all(|m| texte.contains(m))
        })
        .collect()
}

/// Erreurs de confort (champ, message) ; vide si l'envoi peut être tenté.
pub fn erreurs_formulaire(s: &SaisieFormulaire, niveaux: &[String]) -> Vec<(String, String)> {
    let mut e = Vec::new();
    if s.eleve_nom.trim().is_empty() {
        e.push(("pi-eleve-nom".into(), "Nom de l'élève obligatoire".into()));
    }
    if s.eleve_prenom.trim().is_empty() {
        e.push((
            "pi-eleve-prenom".into(),
            "Prénom de l'élève obligatoire".into(),
        ));
    }
    if !s.eleve_naissance.trim().is_empty()
        && chrono::NaiveDate::parse_from_str(s.eleve_naissance.trim(), "%Y-%m-%d").is_err()
    {
        e.push((
            "pi-eleve-naissance".into(),
            "Date de naissance invalide".into(),
        ));
    }
    if !niveaux.is_empty() && !niveaux.iter().any(|n| n == &s.niveau) {
        e.push(("pi-niveau".into(), "Choisissez un niveau".into()));
    }
    if s.resp_nom.trim().is_empty() {
        e.push(("pi-resp-nom".into(), "Votre nom est obligatoire".into()));
    }
    if s.second {
        if s.second_nom.trim().is_empty() {
            e.push((
                "pi-second-nom".into(),
                "Nom du second parent obligatoire".into(),
            ));
        }
        let email = s.second_email.trim();
        if !s.second_meme_foyer && email.is_empty() {
            e.push((
                "pi-second-email".into(),
                "Parents séparés : l'e-mail du second parent est obligatoire".into(),
            ));
        } else if !email.is_empty() && !email_plausible(email) {
            e.push(("pi-second-email".into(), "Adresse e-mail invalide".into()));
        }
    }
    e
}

/// Corps envoyé au serveur (le responsable 1 reçoit l'adresse vérifiée côté serveur).
pub fn corps_preinscription(campagne_id: Uuid, s: &SaisieFormulaire) -> PreinscriptionBody {
    PreinscriptionBody {
        campagne_id,
        utiliser_mes_infos: s.utiliser_mes_infos,
        enregistrer_profil: s.enregistrer_profil,
        eleve: EleveFormulaireDto {
            nom: s.eleve_nom.trim().into(),
            prenom: s.eleve_prenom.trim().into(),
            date_naissance: chrono::NaiveDate::parse_from_str(s.eleve_naissance.trim(), "%Y-%m-%d")
                .ok(),
            niveau_demande: opt(&s.niveau),
            regime_demande: opt(&s.regime),
            etablissement_origine: opt(&s.etablissement_origine),
            lieu_naissance: opt(&s.lieu_naissance),
            parcours_demande: opt(&s.filiere),
            ..Default::default()
        },
        responsable: ResponsableFormulaireDto {
            nom: s.resp_nom.trim().into(),
            prenom: opt(&s.resp_prenom),
            telephone: opt(&s.resp_telephone),
            adresse: opt(&s.resp_adresse),
            lien: opt(&s.resp_lien),
            meme_foyer: true,
            autorite_parentale: true,
            reserve: s.resp_adresse_protegee.then(|| ReserveResponsableDto {
                adresse_a_proteger: true,
                ..Default::default()
            }),
            ..Default::default()
        },
        second_parent: s.second.then(|| ResponsableFormulaireDto {
            nom: s.second_nom.trim().into(),
            prenom: opt(&s.second_prenom),
            email: opt(&s.second_email),
            lien: opt(&s.second_lien),
            meme_foyer: s.second_meme_foyer,
            autorite_parentale: true,
            reserve: s.second_ne_pas_solliciter.then(|| ReserveResponsableDto {
                ne_pas_solliciter: true,
                ..Default::default()
            }),
            ..Default::default()
        }),
    }
}

/// Niveaux saisis « 6EME:120, 5EME » (capacité facultative après « : »).
pub fn niveaux_depuis_texte(t: &str) -> Result<Vec<NiveauCampagneDto>, String> {
    let mut v = Vec::new();
    for morceau in t
        .split([',', '\n'])
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        let (code, cap) = match morceau.split_once(':') {
            Some((c, n)) => {
                let n = n
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("capacité illisible : « {morceau} »"))?;
                (c.trim(), Some(n))
            }
            None => (morceau, None),
        };
        v.push(NiveauCampagneDto {
            code: code.to_uppercase(),
            capacite: cap,
        });
    }
    Ok(v)
}

/// Règles saisies à la création d'une campagne. `None` quand tout est laissé tel quel : le serveur pose alors les
/// valeurs de départ de la nature.
pub fn regles_saisies(
    nature: &str,
    delai_jours: &str,
    date_limite: &str,
    deux_responsables: bool,
    motif: &str,
) -> Result<Option<ReglesCampagneDto>, String> {
    let (delai_jours, date_limite) = (delai_jours.trim(), date_limite.trim());
    if delai_jours.is_empty()
        && date_limite.is_empty()
        && !deux_responsables
        && motif == "facultatif"
    {
        return Ok(None);
    }
    let delai = if delai_jours.is_empty() {
        None
    } else {
        match delai_jours.parse::<i16>() {
            Ok(n) if (2..=30).contains(&n) => Some(n),
            _ => return Err("Le délai de réponse va de 2 à 30 jours.".to_string()),
        }
    };
    let date = if date_limite.is_empty() {
        None
    } else {
        Some(
            chrono::NaiveDate::parse_from_str(date_limite, "%Y-%m-%d")
                .map_err(|_| "Date limite illisible.".to_string())?,
        )
    };
    let reinscription = nature == "reinscription";
    Ok(Some(ReglesCampagneDto {
        accord_responsables: if deux_responsables {
            "tous_les_titulaires"
        } else {
            "un_seul"
        }
        .to_string(),
        decision_requise: !reinscription,
        motif_communique: motif.to_string(),
        mode_reinscription: reinscription.then(|| "explicite".to_string()),
        date_limite_famille: date,
        delai_reponse_jours: delai,
        ..ReglesCampagneDto::default()
    }))
}

/// Pièces saisies une par ligne : « code ; libellé ; facultative » (obligatoire par défaut).
pub fn pieces_depuis_texte(t: &str) -> Result<Vec<PieceCampagneDto>, String> {
    let mut v = Vec::new();
    for ligne in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut champs = ligne.split(';').map(str::trim);
        let code = champs.next().unwrap_or_default().to_lowercase();
        let libelle = champs.next().unwrap_or_default().to_string();
        if code.is_empty() || libelle.is_empty() {
            return Err(format!("pièce « {ligne} » : code et libellé attendus"));
        }
        let facultative = champs
            .next()
            .is_some_and(|f| f.eq_ignore_ascii_case("facultative"));
        v.push(PieceCampagneDto {
            code,
            libelle,
            obligatoire: !facultative,
        });
    }
    Ok(v)
}

/// Lien d'accord reçu par e-mail (`?d=<demande>&t=<jeton>`) : les deux, ou rien.
pub fn lien_accord(demande: Option<String>, jeton: Option<String>) -> Option<(Uuid, String)> {
    let demande = Uuid::parse_str(demande?.trim()).ok()?;
    let jeton = jeton_de_requete(&format!("jeton={}", jeton?))?;
    Some((demande, jeton))
}

/// Ce que la page d'accord propose selon l'état de la demande.
pub fn phrase_etat_accord(etat: &str) -> Option<&'static str> {
    match etat {
        "envoyee" => None,
        "repondue" => {
            Some("Votre réponse est déjà enregistrée. L'établissement vous tiendra informé(e).")
        }
        "expiree" => {
            Some("Ce lien a expiré. Demandez à l'établissement de vous en envoyer un nouveau.")
        }
        _ => {
            Some("Cette demande n'est plus d'actualité. Contactez l'établissement en cas de doute.")
        }
    }
}

/// Jeton d'invitation lu dans la chaîne de requête (`?jeton=…`), borné.
pub fn jeton_de_requete(requete: &str) -> Option<String> {
    requete
        .trim_start_matches('?')
        .split('&')
        .find_map(|kv| kv.strip_prefix("jeton="))
        .map(str::to_string)
        .filter(|j| !j.is_empty() && j.len() <= 256 && j.chars().all(|c| c.is_ascii_alphanumeric()))
}

// ---------------------------------------------------------------------------
// Validation : rapprochement humain (I0) des responsables et de l'élève
// ---------------------------------------------------------------------------

/// Valeurs des listes de choix du rapprochement.
pub const CHOIX_NOUVEAU: &str = "nouveau";

/// Libellé d'une personne candidate : jamais d'identifiant technique, e-mail déjà masqué par
/// le serveur.
pub fn libelle_candidat(c: &PersonneCandidateDto) -> String {
    let nom = format!("{} {}", c.prenom.clone().unwrap_or_default(), c.nom)
        .trim()
        .to_string();
    let raison = if c.raison == "email" {
        "même adresse e-mail"
    } else {
        "même nom et prénom"
    };
    let mut morceaux = vec![nom];
    if let Some(e) = c.email_masque.as_deref().filter(|e| !e.is_empty()) {
        morceaux.push(e.to_string());
    }
    morceaux.push(raison.to_string());
    if c.a_un_compte {
        morceaux.push("a déjà un compte".to_string());
    }
    morceaux.join(" · ")
}

/// Choix d'une fiche pour un responsable : aucune par défaut (le choix est humain).
pub fn options_personne(r: &ResponsableCorrespondancesDto) -> Vec<(String, String)> {
    std::iter::once((String::new(), "— Choisir —".to_string()))
        .chain(r.candidats.iter().map(|c| {
            (
                c.personne_id.to_string(),
                format!("Rattacher à : {}", libelle_candidat(c)),
            )
        }))
        .chain(std::iter::once((
            CHOIX_NOUVEAU.to_string(),
            "Créer une nouvelle fiche (ce n'est pas la même personne)".to_string(),
        )))
        .collect()
}

/// Foyers proposés pour la personne choisie ; vide si elle n'en a pas (nouveau foyer).
pub fn options_foyer(c: &PersonneCandidateDto) -> Vec<(String, String)> {
    std::iter::once((String::new(), "— Choisir —".to_string()))
        .chain(c.foyers.iter().map(|f| {
            (
                f.foyer_id.to_string(),
                format!("Foyer existant : {}", f.libelle),
            )
        }))
        .chain(std::iter::once((
            CHOIX_NOUVEAU.to_string(),
            "Nouveau foyer".to_string(),
        )))
        .collect()
}

/// Ce que la personne a choisi à l'écran pour un responsable (valeurs des listes ci-dessus).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChoixSaisi {
    pub personne: String,
    pub foyer: String,
}

/// Construit le corps de validation depuis les choix saisis, ou dit ce qui manque (le serveur
/// reste l'autorité : cette fonction évite seulement un aller-retour inutile).
/// `responsables` : un `ChoixSaisi` par entrée de `corr.responsables`, dans le même ordre ;
/// `eleve` : `""` (non choisi), `"nouveau"` ou l'identifiant de la fiche existante.
pub fn construire_validation(
    corr: &CorrespondancesDto,
    responsables: &[ChoixSaisi],
    eleve: &str,
    confirme_responsables_existants: bool,
) -> Result<ValidationBody, String> {
    let mut resolutions = Vec::new();
    for (r, saisi) in corr.responsables.iter().zip(responsables) {
        if r.candidats.is_empty() {
            continue;
        }
        let personne = match saisi.personne.as_str() {
            "" => {
                return Err(format!(
                    "Responsable {} : choisissez la fiche existante ou « nouvelle fiche ».",
                    r.rang
                ))
            }
            CHOIX_NOUVEAU => ChoixPersonne::Nouvelle,
            id => ChoixPersonne::Existante {
                personne_id: id.parse().map_err(|_| "Fiche inconnue.".to_string())?,
            },
        };
        let foyer = match &personne {
            ChoixPersonne::Nouvelle => None,
            ChoixPersonne::Existante { personne_id } => {
                let a_des_foyers = r
                    .candidats
                    .iter()
                    .find(|c| c.personne_id == *personne_id)
                    .is_some_and(|c| !c.foyers.is_empty());
                if !a_des_foyers {
                    Some(ChoixFoyer::Nouveau)
                } else {
                    match saisi.foyer.as_str() {
                        "" => {
                            return Err(format!(
                            "Responsable {} : choisissez un foyer existant ou « nouveau foyer ».",
                            r.rang
                        ))
                        }
                        CHOIX_NOUVEAU => Some(ChoixFoyer::Nouveau),
                        id => Some(ChoixFoyer::Existant {
                            foyer_id: id.parse().map_err(|_| "Foyer inconnu.".to_string())?,
                        }),
                    }
                }
            }
        };
        resolutions.push(ResolutionResponsable {
            responsable_id: r.responsable_id,
            personne,
            foyer,
        });
    }
    let eleve = if corr.eleves.is_empty() {
        None
    } else {
        Some(match eleve {
            "" => return Err("Élève : une fiche porte déjà ce nom ou cet INE, choisissez.".into()),
            CHOIX_NOUVEAU => ChoixEleve::Nouveau,
            id => {
                let eleve_id = id
                    .parse()
                    .map_err(|_| "Fiche élève inconnue.".to_string())?;
                let lies = corr
                    .eleves
                    .iter()
                    .find(|e| e.eleve_id == eleve_id)
                    .map_or(0, |e| e.responsables_lies);
                if lies > 0 && !confirme_responsables_existants {
                    return Err(
                        "Cette fiche a déjà des responsables : confirmez que le dossier peut leur être rattaché."
                            .into(),
                    );
                }
                ChoixEleve::Existant {
                    eleve_id,
                    confirme_responsables_existants,
                }
            }
        })
    };
    Ok(ValidationBody {
        responsables: resolutions,
        eleve,
        ..Default::default()
    })
}

/// Statut d'une campagne (distinct du statut d'un dossier : « brouillon » y est un brouillon).
/// Une pièce déjà acceptée ou refusée n'a plus de boutons de décision (l'état est affiché) ;
/// une nouvelle remise par la famille la repasse à « déposée ».
pub fn piece_a_decider(statut: &str) -> bool {
    !matches!(statut, "acceptee" | "refusee")
}

pub fn libelle_statut_campagne(statut: &str) -> &'static str {
    match statut {
        "brouillon" => "Brouillon",
        "planifiee" => "Programmée",
        autre => libelle_statut(autre),
    }
}

/// Préréglages du §4.6 de `03_INSCRIPTIONS.md` : `(code, libellé)`.
pub const PROFILS_CAMPAGNE: [(&str, &str); 3] = [
    ("public", "Établissement public (élèves affectés)"),
    ("prive_contrat", "Privé sous contrat (admission)"),
    ("hors_contrat", "Privé hors contrat (admission)"),
];

/// Ce qu'un profil pré-remplit dans « Nouvelle campagne » : `(nature, accord de tous les titulaires)`. La personne
/// reste libre de tout changer ensuite.
pub fn preregle_campagne(profil: &str) -> Option<(&'static str, bool)> {
    match profil {
        "public" => Some(("affectes", false)),
        "prive_contrat" | "hors_contrat" => Some(("admission", true)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmee_une_fois_le_bouton_ne_redemande_plus_de_confirmer() {
        assert!(deja_confirmee("deposee"));
        assert!(!deja_confirmee("brouillon"));
    }

    #[test]
    fn places_et_capacite() {
        assert_eq!(capacite_saisie(" "), Ok(None));
        assert_eq!(capacite_saisie("28"), Ok(Some(28)));
        assert!(capacite_saisie("-1").is_err());
        assert_eq!(libelle_places(Some(30), Some(-2)), "30, dépassement de 2");
        assert_eq!(libelle_places(None, None), "Sans limite");
    }

    #[test]
    fn regles_de_campagne_laissees_au_serveur_si_rien_n_est_saisi() {
        assert_eq!(
            regles_saisies("admission", "", "", false, "facultatif"),
            Ok(None)
        );
        assert!(regles_saisies("admission", "45", "", false, "facultatif").is_err());
        let r = regles_saisies("reinscription", "10", "2027-05-31", true, "jamais")
            .unwrap()
            .unwrap();
        assert!(!r.decision_requise);
        assert_eq!(r.mode_reinscription.as_deref(), Some("explicite"));
        assert_eq!(r.accord_responsables, "tous_les_titulaires");
        assert_eq!(r.delai_reponse_jours, Some(10));
    }

    #[test]
    fn code_et_email() {
        assert_eq!(code_saisi(" 123 456 "), Some("123456".into()));
        assert_eq!(code_saisi("12345"), None);
        assert_eq!(code_saisi("12345a"), None);
        assert!(email_plausible("a@b.fr"));
        assert!(!email_plausible("a@b"));
        assert!(!email_plausible("@b.fr"));
    }

    #[test]
    fn reserves_declarees_a_la_preinscription() {
        let mut s = SaisieFormulaire {
            eleve_nom: "Martin".into(),
            eleve_prenom: "Rose".into(),
            niveau: "4EME".into(),
            resp_nom: "Martin".into(),
            second: true,
            second_nom: "Martin".into(),
            second_prenom: "Marc".into(),
            second_lien: "pere".into(),
            second_meme_foyer: false,
            second_email: "marc@exemple.fr".into(),
            ..Default::default()
        };
        // Sans case cochée : aucune réserve n'est envoyée (le champ reste absent).
        let b = corps_preinscription(Uuid::nil(), &s);
        assert!(b.responsable.reserve.is_none());
        assert!(b.second_parent.as_ref().unwrap().reserve.is_none());
        assert_eq!(
            b.second_parent.as_ref().unwrap().lien.as_deref(),
            Some("pere")
        );
        // Cases cochées : une seule réserve par personne, et seulement celle demandée.
        s.resp_adresse_protegee = true;
        s.second_ne_pas_solliciter = true;
        let b = corps_preinscription(Uuid::nil(), &s);
        let r1 = b.responsable.reserve.expect("réserve du déposant");
        assert!(r1.adresse_a_proteger && !r1.ne_pas_solliciter);
        let r2 = b
            .second_parent
            .unwrap()
            .reserve
            .expect("réserve du second parent");
        assert!(r2.ne_pas_solliciter && !r2.adresse_a_proteger);
    }

    #[test]
    fn formulaire_parents_separes() {
        let mut s = SaisieFormulaire {
            eleve_nom: "Lovegood".into(),
            eleve_prenom: "Luna".into(),
            niveau: "6EME".into(),
            resp_nom: "Lovegood".into(),
            second: true,
            second_nom: "Lovegood".into(),
            second_meme_foyer: false,
            ..Default::default()
        };
        let e = erreurs_formulaire(&s, &["6EME".into()]);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].0, "pi-second-email");
        s.second_email = "mere@exemple.fr".into();
        assert!(erreurs_formulaire(&s, &["6EME".into()]).is_empty());
        assert!(!erreurs_formulaire(&s, &["5EME".into()]).is_empty());
        let b = corps_preinscription(Uuid::nil(), &s);
        assert_eq!(
            b.second_parent.as_ref().unwrap().email.as_deref(),
            Some("mere@exemple.fr")
        );
        assert!(!b.second_parent.unwrap().meme_foyer);
        assert_eq!(
            b.responsable.email, None,
            "l'adresse vérifiée est posée par le serveur"
        );
    }

    #[test]
    fn pre_remplissage_modifiable() {
        let mut s = SaisieFormulaire::default();
        pre_remplir(
            &mut s,
            &ProfilDto {
                nom: Some("Potter".into()),
                prenom: Some("Lily".into()),
                ..Default::default()
            },
        );
        assert_eq!(
            (s.resp_nom.as_str(), s.resp_prenom.as_str()),
            ("Potter", "Lily")
        );
        assert!(s.utiliser_mes_infos);
        s.resp_prenom = "James".into();
        assert_eq!(
            corps_preinscription(Uuid::nil(), &s)
                .responsable
                .prenom
                .as_deref(),
            Some("James")
        );
    }

    #[test]
    fn saisie_de_campagne() {
        let n = niveaux_depuis_texte("6eme:120, 5EME").unwrap();
        assert_eq!(n.len(), 2);
        assert_eq!((n[0].code.as_str(), n[0].capacite), ("6EME", Some(120)));
        assert_eq!(n[1].capacite, None);
        assert!(niveaux_depuis_texte("6EME:beaucoup").is_err());
        let p = pieces_depuis_texte("livret ; Livret scolaire\nphoto;Photo;facultative\n").unwrap();
        assert_eq!(p.len(), 2);
        assert!(p[0].obligatoire && !p[1].obligatoire);
        assert!(pieces_depuis_texte("seulcode").is_err());
    }

    #[test]
    fn jeton_invitation() {
        assert_eq!(jeton_de_requete("?jeton=abc123"), Some("abc123".into()));
        assert_eq!(jeton_de_requete("?x=1&jeton=abc"), Some("abc".into()));
        assert_eq!(jeton_de_requete("?jeton=<script>"), None);
        assert_eq!(jeton_de_requete(""), None);
    }

    #[test]
    fn libelles_et_tons() {
        assert_eq!(libelle_statut("validee"), "Inscription validée");
        assert_eq!(libelle_statut("inconnu"), "Autre");
        assert!(matches!(ton_statut("refuse"), TonEtat::Mal));
        let pieces = vec![
            PieceDossierDto {
                code: "a".into(),
                libelle: "A".into(),
                obligatoire: true,
                statut: "refusee".into(),
                nom_fichier: None,
                motif_refus: Some("x".into()),
            },
            PieceDossierDto {
                code: "b".into(),
                libelle: "B".into(),
                obligatoire: false,
                statut: "attendue".into(),
                nom_fichier: None,
                motif_refus: None,
            },
        ];
        assert_eq!(pieces_a_fournir(&pieces).len(), 1);
    }

    fn candidat(nom: &str, foyers: usize) -> PersonneCandidateDto {
        use ent_web_api::types_inscriptions::FoyerCandidatDto;
        PersonneCandidateDto {
            personne_id: Uuid::from_u128(7),
            nom: nom.into(),
            prenom: Some("Ines".into()),
            email_masque: Some("i***@exemple.lab".into()),
            raison: "email".into(),
            a_un_compte: true,
            foyers: (0..foyers)
                .map(|i| FoyerCandidatDto {
                    foyer_id: Uuid::from_u128(100 + i as u128),
                    libelle: "Foyer Martin".into(),
                })
                .collect(),
        }
    }

    #[test]
    fn validation_exige_un_choix_humain_par_responsable() {
        let corr = CorrespondancesDto {
            eleves: vec![],
            responsables: vec![ResponsableCorrespondancesDto {
                responsable_id: Uuid::from_u128(1),
                rang: 1,
                candidats: vec![candidat("Martin", 1)],
            }],
        };
        // Rien choisi : refus local, jamais de rapprochement implicite.
        let vide = [ChoixSaisi::default()];
        assert!(construire_validation(&corr, &vide, "", false).is_err());
        // Fiche existante avec foyer : le foyer doit aussi être choisi.
        let sans_foyer = [ChoixSaisi {
            personne: Uuid::from_u128(7).to_string(),
            foyer: String::new(),
        }];
        assert!(construire_validation(&corr, &sans_foyer, "", false).is_err());
        let complet = [ChoixSaisi {
            personne: Uuid::from_u128(7).to_string(),
            foyer: Uuid::from_u128(100).to_string(),
        }];
        let b = construire_validation(&corr, &complet, "", false).unwrap();
        assert!(matches!(
            b.responsables[0].personne,
            ChoixPersonne::Existante { .. }
        ));
        assert!(matches!(
            b.responsables[0].foyer,
            Some(ChoixFoyer::Existant { .. })
        ));
        // « Nouvelle fiche » : pas de foyer à choisir.
        let nouvelle = [ChoixSaisi {
            personne: CHOIX_NOUVEAU.into(),
            foyer: String::new(),
        }];
        let b = construire_validation(&corr, &nouvelle, "", false).unwrap();
        assert!(matches!(
            b.responsables[0].personne,
            ChoixPersonne::Nouvelle
        ));
        assert!(b.responsables[0].foyer.is_none());
        // Personne sans foyer : nouveau foyer d'office.
        let corr0 = CorrespondancesDto {
            eleves: vec![],
            responsables: vec![ResponsableCorrespondancesDto {
                responsable_id: Uuid::from_u128(1),
                rang: 1,
                candidats: vec![candidat("Martin", 0)],
            }],
        };
        let choix = [ChoixSaisi {
            personne: Uuid::from_u128(7).to_string(),
            foyer: String::new(),
        }];
        let b = construire_validation(&corr0, &choix, "", false).unwrap();
        assert!(matches!(b.responsables[0].foyer, Some(ChoixFoyer::Nouveau)));
    }

    #[test]
    fn validation_ancien_eleve_demande_la_confirmation_des_responsables() {
        use ent_web_api::types_inscriptions::EleveCandidatDto;
        let eleve_id = Uuid::from_u128(9);
        let corr = CorrespondancesDto {
            eleves: vec![EleveCandidatDto {
                eleve_id,
                nom: "Martin".into(),
                prenom: "Rose".into(),
                date_naissance: None,
                statut: "sorti".into(),
                ine_identique: false,
                responsables_lies: 2,
            }],
            responsables: vec![],
        };
        assert!(construire_validation(&corr, &[], "", false).is_err());
        let id = eleve_id.to_string();
        assert!(construire_validation(&corr, &[], &id, false).is_err());
        let b = construire_validation(&corr, &[], &id, true).unwrap();
        assert!(matches!(
            b.eleve,
            Some(ChoixEleve::Existant {
                confirme_responsables_existants: true,
                ..
            })
        ));
        let b = construire_validation(&corr, &[], CHOIX_NOUVEAU, false).unwrap();
        assert!(matches!(b.eleve, Some(ChoixEleve::Nouveau)));
        // Aucune correspondance : corps vide, rien à choisir.
        let rien = CorrespondancesDto {
            eleves: vec![],
            responsables: vec![],
        };
        let b = construire_validation(&rien, &[], "", false).unwrap();
        assert!(b.responsables.is_empty() && b.eleve.is_none());
    }

    #[test]
    fn pas_de_boutons_apres_decision_de_la_piece() {
        assert!(piece_a_decider("deposee"));
        assert!(piece_a_decider("attendue"));
        assert!(!piece_a_decider("acceptee"));
        assert!(!piece_a_decider("refusee"));
    }

    #[test]
    fn libelles_de_rapprochement_sans_identifiant_technique() {
        let l = libelle_candidat(&candidat("Martin", 1));
        assert!(
            l.contains("Ines Martin")
                && l.contains("même adresse e-mail")
                && l.contains("a déjà un compte")
        );
        assert!(!l.contains("0000"));
        assert_eq!(libelle_statut_campagne("brouillon"), "Brouillon");
        assert_eq!(libelle_statut_campagne("ouverte"), "Ouverte");
    }

    #[test]
    fn la_file_se_filtre_par_nom_sans_accent_reference_et_etat() {
        let d = |nom: &str, statut: &str, reference: &str| DossierResumeDto {
            id: Uuid::from_u128(1),
            campagne_id: Uuid::from_u128(1),
            nature: "preinscription".into(),
            statut: statut.into(),
            eleve_nom: nom.into(),
            eleve_prenom: "Zoé".into(),
            niveau_demande: None,
            eleve_id: None,
            depose_le: None,
            pieces_manquantes: 0,
            etat: String::new(),
            reference: reference.into(),
        };
        let l = vec![
            d("Lefèvre", "deposee", "INS-12"),
            d("Martin", "validee", "INS-13"),
        ];
        assert_eq!(filtrer_dossiers(l.clone(), "lefevre zoe", "", "").len(), 1);
        assert_eq!(
            filtrer_dossiers(l.clone(), "ins-13", "", "")[0].eleve_nom,
            "Martin"
        );
        assert_eq!(filtrer_dossiers(l.clone(), "", "validee", "").len(), 1);
        assert!(filtrer_dossiers(l.clone(), "martin", "deposee", "").is_empty());
        assert_eq!(filtrer_dossiers(l.clone(), "  ", "", "").len(), 2);
        let mut college = l;
        college[0].niveau_demande = Some("6EME".into());
        college[1].niveau_demande = Some("CM2".into());
        assert_eq!(filtrer_dossiers(college, "", "", "Collège").len(), 1);
        assert_eq!(site_du_niveau("2NDE"), Some("Lycée"));
        assert_eq!(site_du_niveau("CPGE"), Some("Supérieur"));
        assert_eq!(site_du_niveau("divers"), None);
    }

    #[test]
    fn la_filiere_ne_vaut_que_pour_le_niveau_choisi_et_si_la_campagne_la_demande() {
        let mut f = FormulaireCampagneDto {
            lieu_naissance: true,
            filiere: true,
            parcours: vec![ent_web_api::types_inscriptions::ParcoursNiveauDto {
                niveau: "2NDE".into(),
                code: "euro".into(),
            }],
        };
        assert_eq!(filiere_retenue(&f, "2NDE", "euro"), "euro");
        assert_eq!(filiere_retenue(&f, "6EME", "euro"), "");
        f.filiere = false;
        assert!(filieres_du_niveau(&f, "2NDE").is_empty());
    }

    #[test]
    fn lien_d_accord_complet_ou_rien() {
        let d = Uuid::from_u128(7);
        assert_eq!(
            lien_accord(Some(d.to_string()), Some("ab12".into())),
            Some((d, "ab12".into()))
        );
        assert_eq!(lien_accord(Some(d.to_string()), None), None);
        assert_eq!(lien_accord(Some("x".into()), Some("ab12".into())), None);
        assert_eq!(lien_accord(Some(d.to_string()), Some("<b>".into())), None);
        assert!(phrase_etat_accord("envoyee").is_none());
        assert!(phrase_etat_accord("expiree").is_some());
    }

    #[test]
    fn prereglages_par_profil() {
        assert_eq!(preregle_campagne("public"), Some(("affectes", false)));
        assert_eq!(preregle_campagne("hors_contrat"), Some(("admission", true)));
        assert_eq!(preregle_campagne(""), None);
        assert!(PROFILS_CAMPAGNE
            .iter()
            .all(|(c, _)| preregle_campagne(c).is_some()));
    }
}
