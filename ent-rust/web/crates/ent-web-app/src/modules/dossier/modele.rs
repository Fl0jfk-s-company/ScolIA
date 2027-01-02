//! Logique d'écran pure de la fiche élève 360° (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier décisive ici : le serveur reste l'autorité (droits, parts = 100 %,
//! motif de suspension, minimisation). Ces fonctions ne font que préparer l'affichage et
//! éviter un aller-retour évident (champ vide, somme des parts).

use chrono::NaiveDate;
use ent_web_api::{
    ActionFicheDto, AjoutResponsableBody, ContactBody, EntreeChronologieDto, FicheEleveDto,
    InterdictionBody, LienBody, LienEnAttenteEleveDto, MasquageDto, PayeurPartDto, PayeursBody,
    PersonneBody, PersonneDto, ReglageResponsableInterditBody, ReglageResponsableInterditDto,
    ReglageRubrique, ReglerRubriquesBody, ResponsableDto, RubriqueLienDto, RubriquesLienDto,
};
use uuid::Uuid;

/// Codes d'action du catalogue serveur utilisés par la fiche.
pub const ACTION_PERSONNES: &str = "personnes.gerer";
pub const ACTION_PAYEURS: &str = "payeurs.definir";
/// Texte de l'alerte « ne pas solliciter » d'une fiche (personnel).
pub fn libelle_protection(p: &ent_web_api::ProtectionFicheDto) -> String {
    if p.confirmee {
        format!(
            "{} : ne pas solliciter (confirmé par la direction)",
            p.designation
        )
    } else {
        format!(
            "{} : ne pas solliciter (déclaré, à confirmer par la direction)",
            p.designation
        )
    }
}

/// Libellé de chaque foyer. Deux foyers distincts de même libellé (parents séparés : « Foyer
/// MARTIN » deux fois) sont distingués par le prénom de leurs responsables.
pub fn libelles_foyers(
    responsables: &[ent_web_api::ResponsableDto],
) -> std::collections::HashMap<uuid::Uuid, String> {
    use std::collections::HashMap;
    let mut base: HashMap<uuid::Uuid, (String, Vec<String>)> = HashMap::new();
    for r in responsables {
        if let Some(id) = r.foyer_id {
            let e = base.entry(id).or_insert_with(|| {
                (
                    r.foyer_libelle.clone().unwrap_or_else(|| "Foyer".into()),
                    Vec::new(),
                )
            });
            let nom = r
                .personne
                .prenom
                .clone()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or_else(|| r.personne.nom.clone());
            if !e.1.contains(&nom) {
                e.1.push(nom);
            }
        }
    }
    let mut compte: HashMap<String, usize> = HashMap::new();
    for (l, _) in base.values() {
        *compte.entry(l.clone()).or_default() += 1;
    }
    base.into_iter()
        .map(|(id, (l, noms))| {
            let doublon = compte.get(&l).copied().unwrap_or(0) > 1;
            let texte = if doublon && !noms.is_empty() {
                format!("{l} ({})", noms.join(", "))
            } else {
                l
            };
            (id, texte)
        })
        .collect()
}

pub const ACTION_SUSPENDRE: &str = "liens.suspendre";

/// L'action est-elle proposée par le serveur pour cette fiche ?
pub fn peut(actions: &[ActionFicheDto], code: &str) -> bool {
    actions.iter().any(|a| a.code == code)
}

/// État d'un lien de responsabilité, pour l'affichage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EtatLien {
    Actif,
    Suspendu,
    Termine,
    AVenir,
}

impl EtatLien {
    pub fn libelle(self) -> &'static str {
        match self {
            EtatLien::Actif => "Actif",
            EtatLien::Suspendu => "Suspendu",
            EtatLien::Termine => "Terminé",
            EtatLien::AVenir => "À venir",
        }
    }
}

/// État d'un lien : suspension d'abord, puis dates (le drapeau `actif` du serveur fait foi).
pub fn etat_lien(r: &ResponsableDto, jour: NaiveDate) -> EtatLien {
    if r.suspendu_le.is_some() {
        EtatLien::Suspendu
    } else if r.date_fin.is_some_and(|f| f < jour) {
        EtatLien::Termine
    } else if r.date_debut.is_some_and(|d| d > jour) {
        EtatLien::AVenir
    } else if r.actif {
        EtatLien::Actif
    } else {
        // Le serveur dit inactif sans raison visible (personne fusionnée…).
        EtatLien::Suspendu
    }
}

/// Message à afficher à la place d'un groupe de champs fermé (lot A1) : `None` si le groupe est
/// ouvert. Un champ vide n'est jamais ambigu : absent ≠ masqué.
pub fn message_masque(masque: &[MasquageDto], groupe: &str) -> Option<String> {
    masque
        .iter()
        .find(|m| m.groupe == groupe)
        .map(|m| match &m.action_a_demander {
            Some(a) => format!("{} (droit à demander : {a})", m.message),
            None => m.message.clone(),
        })
}

pub fn libelle_garde(g: Option<&str>) -> &'static str {
    match g {
        Some("exclusive") => "Garde exclusive",
        Some("alternee") => "Garde alternée",
        Some("aucune") => "Sans garde",
        _ => "Garde non renseignée",
    }
}

/// Objets d'une interdiction, avec le libellé de la case (l'ordre est celui de l'écran).
pub const OBJETS_INTERDICTION: [(&str, &str); 4] = [
    ("remise", "Ne pas lui remettre l'élève"),
    ("visite", "Pas de visite"),
    ("contact_eleve", "Pas de contact avec l'élève"),
    (
        "communication",
        "Aucune communication de l'établissement avec cette personne",
    ),
];

pub const FONDEMENTS_INTERDICTION: [(&str, &str); 5] = [
    ("decision_justice", "Décision de justice"),
    ("ordonnance_protection", "Ordonnance de protection"),
    ("decision_ase", "Décision de l'aide sociale à l'enfance"),
    ("demande_titulaire", "Demande écrite d'un responsable"),
    ("decision_etablissement", "Décision de l'établissement"),
];

pub fn libelle_objet_interdiction(code: &str) -> &str {
    OBJETS_INTERDICTION
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

/// Saisie du dialogue « Poser une interdiction ».
#[derive(Clone, Debug, Default)]
pub struct SaisieInterdiction {
    /// Personne de la fiche (identifiant), vide pour une personne hors fiche.
    pub personne: String,
    pub nom_libre: String,
    pub objets: Vec<&'static str>,
    pub fondement: String,
    pub consigne: String,
    pub motif: String,
    /// `AAAA-MM-JJ`, vide : aujourd'hui.
    pub du: String,
    /// Vide : sans fin prévue.
    pub au: String,
}

fn date_facultative(s: &str, champ: &str) -> Result<Option<NaiveDate>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| format!("Date de {champ} invalide."))
}

/// Contrôles de confort avant l'envoi ; le serveur reste l'autorité.
pub fn corps_interdiction(s: &SaisieInterdiction) -> Result<InterdictionBody, String> {
    let personne_id = Uuid::parse_str(s.personne.trim()).ok();
    let nom = s.nom_libre.trim();
    if personne_id.is_none() && nom.is_empty() {
        return Err("Indiquez la personne visée.".into());
    }
    if s.objets.is_empty() {
        return Err("Cochez au moins ce qui est interdit.".into());
    }
    if s.fondement.is_empty() {
        return Err("Indiquez sur quoi repose l'interdiction.".into());
    }
    let consigne = s.consigne.trim();
    if consigne.is_empty() || consigne.chars().count() > 300 {
        return Err("Écrivez la consigne pour l'accueil (300 caractères au plus).".into());
    }
    let du = date_facultative(&s.du, "début")?;
    let au = date_facultative(&s.au, "fin")?;
    if matches!((du, au), (Some(d), Some(a)) if a < d) {
        return Err("La date de fin précède la date de début.".into());
    }
    Ok(InterdictionBody {
        personne_id,
        personne_libelle: personne_id.is_none().then(|| nom.to_string()),
        objet: s.objets.iter().map(|o| o.to_string()).collect(),
        fondement: s.fondement.clone(),
        motif: (!s.motif.trim().is_empty()).then(|| s.motif.trim().to_string()),
        consigne: consigne.to_string(),
        du,
        au,
    })
}

/// « Prénom NOM » d'une personne.
pub fn nom_personne(p: &PersonneDto) -> String {
    match p.prenom.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(pr) => format!("{pr} {}", p.nom.to_uppercase()),
        None => p.nom.to_uppercase(),
    }
}

/// Droits fins accordés par le lien, en clair.
pub fn droits_du_lien(r: &ResponsableDto) -> Vec<&'static str> {
    let mut d = Vec::new();
    if r.peut_voir_notes {
        d.push("notes");
    }
    if r.peut_voir_vs {
        d.push("vie scolaire");
    }
    if r.peut_justifier_absence {
        d.push("justifier");
    }
    if r.peut_autoriser_sorties {
        d.push("sorties");
    }
    d
}

/// Coordonnées affichables (seulement celles que le serveur a envoyées).
pub fn coordonnees(p: &PersonneDto) -> Vec<String> {
    [&p.email, &p.telephone, &p.telephone_2]
        .into_iter()
        .filter_map(|c| c.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .map(str::to_string)
        .collect()
}

/// Libellé d'un domaine de chronologie.
pub fn libelle_domaine(code: &str) -> &'static str {
    match code {
        "dossier" => "Dossier",
        "scolarite" => "Scolarité",
        "vie_scolaire" => "Vie scolaire",
        "notes" => "Évaluations",
        "documents" => "Documents",
        "accompagnement" => "Accompagnement",
        "repas" => "Restauration",
        "finances" => "Finances",
        "sante" => "Santé",
        "psy" => "Psychologie",
        _ => "Autre",
    }
}

/// Domaines présents dans la chronologie, dans un ordre stable, avec leur nombre.
pub fn domaines_presents(entrees: &[EntreeChronologieDto]) -> Vec<(String, usize)> {
    let mut v: Vec<(String, usize)> = Vec::new();
    for e in entrees {
        match v.iter_mut().find(|(d, _)| *d == e.domaine) {
            Some((_, n)) => *n += 1,
            None => v.push((e.domaine.clone(), 1)),
        }
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

pub fn filtrer_chronologie(
    entrees: &[EntreeChronologieDto],
    domaine: Option<&str>,
) -> Vec<EntreeChronologieDto> {
    entrees
        .iter()
        .filter(|e| domaine.is_none_or(|d| e.domaine == d))
        .cloned()
        .collect()
}

/// Section existante du dossier accessible depuis la fiche.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionFiche {
    pub titre: &'static str,
    pub detail: String,
    /// Écran Leptos existant qui traite la section (sinon : consultation seule).
    pub lien: Option<&'static str>,
}

fn pluriel(n: u32, un: &str, plusieurs: &str) -> String {
    pluriel_genre(n, un, plusieurs, false)
}

/// Comme `pluriel`, avec l'accord de « aucun / aucune » (note, sanction, option, bourse…).
fn pluriel_genre(n: u32, un: &str, plusieurs: &str, feminin: bool) -> String {
    match n {
        0 => format!("{} {un}", if feminin { "aucune" } else { "aucun" }),
        1 => format!("1 {un}"),
        _ => format!("{n} {plusieurs}"),
    }
}

/// Sections visibles par le lecteur (selon le serveur) avec leur contenu résumé.
pub fn sections_accessibles(f: &FicheEleveDto, famille: bool) -> Vec<SectionFiche> {
    let s = &f.sections;
    let r = &f.resume;
    let mut v = Vec::new();
    if s.notes {
        v.push(SectionFiche {
            titre: "Évaluations",
            detail: pluriel_genre(r.notes, "note", "notes", true),
            lien: None,
        });
    }
    if s.vs {
        v.push(SectionFiche {
            titre: "Vie scolaire",
            // Socle 13, lot D14 : les sanctions et incidents de l'ancienne génération sont retirés ; la discipline
            // a ses propres écrans (brique `discipline`), avec leurs règles de visibilité.
            detail: pluriel(r.carnet, "mot du carnet", "mots du carnet"),
            lien: Some(if famille {
                "/web/absences"
            } else {
                "/web/vie-scolaire"
            }),
        });
    }
    if s.documents {
        v.push(SectionFiche {
            titre: "Documents",
            detail: pluriel(r.documents, "document", "documents"),
            lien: None,
        });
    }
    if s.options {
        v.push(SectionFiche {
            titre: "Options",
            detail: pluriel_genre(r.options, "option", "options", true),
            lien: None,
        });
    }
    if s.dispositifs {
        v.push(SectionFiche {
            titre: "Accompagnement",
            detail: pluriel(r.dispositifs, "dispositif", "dispositifs"),
            lien: None,
        });
    }
    if s.bourses {
        v.push(SectionFiche {
            titre: "Bourses",
            detail: pluriel_genre(r.bourses, "bourse", "bourses", true),
            lien: None,
        });
    }
    v
}

/// Écran existant correspondant à une action du catalogue (si la fiche peut y mener).
pub fn lien_action(code: &str) -> Option<&'static str> {
    match code {
        "absences.lire" | "absences.justifier" => Some("/web/vie-scolaire"),
        "messagerie.eleve" => Some("/web/messages/nouveau"),
        _ => None,
    }
}

/// Saisie d'un nouveau responsable (personne + lien).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieResponsable {
    pub nom: String,
    pub prenom: String,
    pub email: String,
    pub telephone: String,
    pub lien: String,
    pub garde: String,
    pub autorite: bool,
    pub voir_notes: bool,
    pub voir_vs: bool,
    pub justifier: bool,
}

fn texte(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|t| !t.is_empty())
}

impl SaisieResponsable {
    /// Personne à créer : nom et nature du lien obligatoires ; e-mail facultatif (D-020).
    pub fn personne(&self) -> Result<PersonneBody, String> {
        let nom = texte(&self.nom).ok_or("Le nom est obligatoire.")?;
        if texte(&self.lien).is_none() {
            return Err("Indiquez la nature du lien (mère, père, tuteur…).".into());
        }
        if let Some(e) = texte(&self.email) {
            if !e.contains('@') {
                return Err("L'adresse e-mail n'est pas valide.".into());
            }
        }
        Ok(PersonneBody {
            nom,
            prenom: texte(&self.prenom),
            email: texte(&self.email),
            telephone: texte(&self.telephone),
            ..Default::default()
        })
    }

    /// Commande unique : nouvelle personne + lien dans une seule requête.
    pub fn ajout(&self) -> Result<AjoutResponsableBody, String> {
        let mut lien = self.lien(Uuid::nil());
        lien.personne_id = None;
        Ok(AjoutResponsableBody {
            nouvelle_personne: Some(self.personne()?),
            lien,
        })
    }

    pub fn lien(&self, personne_id: Uuid) -> LienBody {
        LienBody {
            personne_id: Some(personne_id),
            foyer_id: None,
            lien: self.lien.trim().to_string(),
            autorite_parentale: self.autorite,
            garde: texte(&self.garde),
            date_debut: None,
            date_fin: None,
            peut_voir_notes: self.voir_notes,
            peut_voir_vs: self.voir_vs,
            peut_justifier_absence: self.justifier,
            peut_autoriser_sorties: false,
        }
    }
}

/// Saisie d'un contact d'urgence (nouvelle personne).
pub fn contact_depuis(
    nom: &str,
    prenom: &str,
    telephone: &str,
    relation: &str,
    peut_recuperer: bool,
    jours_recuperation: Vec<i16>,
) -> Result<ContactBody, String> {
    let nom = texte(nom).ok_or("Le nom du contact est obligatoire.")?;
    let telephone = texte(telephone).ok_or("Un contact d'urgence doit avoir un téléphone.")?;
    let relation = texte(relation).ok_or("Indiquez la relation avec l'élève.")?;
    Ok(ContactBody {
        personne_id: None,
        nouvelle_personne: Some(PersonneBody {
            nom,
            prenom: texte(prenom),
            telephone: Some(telephone),
            ..Default::default()
        }),
        relation,
        ordre: 1,
        peut_recuperer,
        jours_recuperation,
        commentaire: None,
    })
}

/// Motif de suspension : obligatoire (3 à 500 caractères).
pub fn valider_motif(motif: &str) -> Result<String, String> {
    let m = motif.trim();
    let n = m.chars().count();
    if !(3..=500).contains(&n) {
        return Err("Le motif est obligatoire (décision de justice, référence…).".into());
    }
    Ok(m.to_string())
}

/// Parts de paiement saisies (texte par lien) → liste à envoyer. Champs vides ignorés ;
/// la somme doit faire 100 % s'il y a au moins un payeur.
pub fn parts_payeurs(saisies: &[(Uuid, String)]) -> Result<Vec<(Uuid, i16)>, String> {
    let mut v = Vec::new();
    for (id, t) in saisies {
        let t = t.trim().trim_end_matches('%').trim();
        if t.is_empty() || t == "0" {
            continue;
        }
        let p: i16 = t
            .parse()
            .map_err(|_| format!("« {t} » n'est pas un pourcentage entier."))?;
        if !(1..=100).contains(&p) {
            return Err("Chaque part est comprise entre 1 et 100 %.".into());
        }
        v.push((*id, p));
    }
    let somme: i32 = v.iter().map(|(_, p)| i32::from(*p)).sum();
    if !v.is_empty() && somme != 100 {
        return Err(format!(
            "La somme des parts fait {somme} % au lieu de 100 %."
        ));
    }
    Ok(v)
}

/// Saisie d'un responsable dans la fenêtre des payeurs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaisiePayeur {
    pub lien_id: Uuid,
    pub part: String,
    pub seul: bool,
    pub partage: bool,
}

/// Corps à envoyer : les parts, qui paie seul, et qui voit sans payer (un payeur voit déjà : sa case de partage est ignorée).
pub fn preparer_payeurs(saisies: &[SaisiePayeur]) -> Result<PayeursBody, String> {
    let textes: Vec<(Uuid, String)> = saisies
        .iter()
        .map(|s| (s.lien_id, s.part.clone()))
        .collect();
    let parts = parts_payeurs(&textes)?;
    if parts.is_empty() {
        return Err("Indiquez au moins un payeur.".into());
    }
    let partages = saisies
        .iter()
        .filter(|s| s.partage && !parts.iter().any(|(l, _)| *l == s.lien_id))
        .map(|s| s.lien_id)
        .collect();
    Ok(PayeursBody {
        payeurs: parts
            .into_iter()
            .map(|(lien_id, part)| PayeurPartDto {
                lien_id,
                part,
                seul: Some(saisies.iter().any(|s| s.lien_id == lien_id && s.seul)),
            })
            .collect(),
        partages: Some(partages),
    })
}

/// Ce que dit la fiche du payeur : sa part, et s'il paie à part de son foyer.
pub fn mention_payeur(r: &ResponsableDto) -> Option<String> {
    if r.est_payeur {
        let seul = if r.paie_seul { ", paie seul" } else { "" };
        return Some(format!("payeur {} %{seul}", r.part_paiement.unwrap_or(0)));
    }
    r.partage_finances
        .then(|| "voit les factures du foyer".to_string())
}

/// Pièces d'identité acceptées au guichet : (code de l'API, libellé). Seul le TYPE est enregistré
/// par le serveur : l'écran ne demande ni numéro, ni copie.
pub const PIECES_IDENTITE: [(&str, &str); 6] = [
    ("carte_identite", "Carte nationale d'identité"),
    ("passeport", "Passeport"),
    ("titre_sejour", "Titre de séjour"),
    ("permis_conduire", "Permis de conduire"),
    ("livret_famille", "Livret de famille"),
    ("autre", "Autre pièce officielle"),
];

/// Libellé d'une pièce à partir de son code (le code inconnu est affiché tel quel).
pub fn libelle_piece(code: &str) -> String {
    PIECES_IDENTITE
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

/// Phrase de la case de confirmation du guichet.
pub const CASE_VERIFICATION: &str =
    "J'ai vérifié une pièce d'identité en cours de validité de cette personne";

/// Contrôle local avant l'envoi : une pièce de la liste fermée et la case cochée. Renvoie le code
/// à transmettre. Le serveur revérifie tout.
pub fn piece_a_envoyer(piece: &str, verifiee: bool) -> Result<String, String> {
    if !PIECES_IDENTITE.iter().any(|(c, _)| *c == piece) {
        return Err("Choisissez le type de pièce d'identité présentée.".into());
    }
    if !verifiee {
        return Err(
            "Confirmez que vous avez vérifié une pièce d'identité en cours de validité.".into(),
        );
    }
    Ok(piece.to_string())
}

/// Texte d'une demande en attente : « NOM Prénom — lien (origine) ».
pub fn libelle_demande(l: &LienEnAttenteEleveDto) -> String {
    let nom = match l.prenom.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => format!("{p} {}", l.nom.to_uppercase()),
        None => l.nom.to_uppercase(),
    };
    let origine = match l.source.as_str() {
        "inscription" => "issue d'une inscription",
        _ => "saisie par l'établissement",
    };
    if l.lien.trim().is_empty() {
        format!("{nom} ({origine})")
    } else {
        format!("{nom} · {} ({origine})", l.lien.trim())
    }
}

/// Demandes les plus anciennes d'abord.
pub fn trier_demandes(mut v: Vec<LienEnAttenteEleveDto>) -> Vec<LienEnAttenteEleveDto> {
    v.sort_by(|a, b| {
        a.demande_le
            .cmp(&b.demande_le)
            .then_with(|| a.attente_id.cmp(&b.attente_id))
    });
    v
}

/// Message de retour après une confirmation au guichet.
pub fn message_guichet(lien_cree: bool, nom: &str) -> String {
    if lien_cree {
        format!("Lien confirmé au guichet : {nom} est maintenant responsable de l'élève.")
    } else {
        format!("{nom} était déjà liée à l'élève : la demande est close.")
    }
}

// ---------------------------------------------------------------------------
// Scolarité (statut dérivé, scolarisations, inscriptions annuelles)
// ---------------------------------------------------------------------------

/// Lien de responsabilité en français (le serveur renvoie le code ou le libellé du labo).
pub fn libelle_lien(code: &str) -> String {
    match code {
        "mere" | "mère" => "mère".into(),
        "pere" | "père" => "père".into(),
        "tuteur" => "tuteur ou tutrice".into(),
        "autre" => "autre responsable".into(),
        autre => autre.to_string(),
    }
}

/// Statut dérivé par le serveur (jamais saisi).
pub fn libelle_statut_scolarite(statut: &str) -> &'static str {
    match statut {
        "a_venir" => "Inscrit, entre à la rentrée",
        "scolarise" => "Scolarisé",
        "sorti" => "Sorti de l'établissement",
        "archive" => "Archivé",
        _ => "Statut inconnu",
    }
}

pub fn libelle_motif_entree(motif: &str) -> &'static str {
    match motif {
        "premiere_inscription" => "Première inscription",
        "changement_etablissement" => "Arrivée d'un autre établissement",
        "retour" => "Retour",
        "passage_interne" => "Passage interne",
        "reprise" => "Reprise de données",
        _ => "Motif non précisé",
    }
}

pub fn libelle_etat_inscription(etat: &str) -> &'static str {
    match etat {
        "prevue" => "Prévue",
        "en_cours" => "En cours",
        "terminee" => "Terminée",
        "abandonnee" => "Abandonnée",
        _ => "État inconnu",
    }
}

/// « 2027-2028 » pour une année connue, sinon un libellé neutre (jamais d'identifiant).
pub fn libelle_annee(annee_id: uuid::Uuid, annees: &[(uuid::Uuid, String)]) -> String {
    annees
        .iter()
        .find(|(id, _)| *id == annee_id)
        .map(|(_, l)| format!("Année {l}"))
        .unwrap_or_else(|| "Année scolaire".to_string())
}

/// Phrase de tête : où en est l'élève, et à partir de quand.
pub fn resume_scolarite(statut: &str, entree: Option<chrono::NaiveDate>) -> String {
    let base = libelle_statut_scolarite(statut);
    match (statut, entree) {
        ("a_venir", Some(d)) => format!(
            "{base} — scolarisation à partir du {}",
            d.format("%d/%m/%Y")
        ),
        (_, Some(d)) => format!("{base} — depuis le {}", d.format("%d/%m/%Y")),
        _ => base.to_string(),
    }
}

/// Ce que l'écran dit avant les cases à cocher.
pub fn phrase_rubriques(d: &RubriquesLienDto, nom: &str) -> String {
    if d.verrouille {
        format!("{nom} fait l'objet d'une interdiction de communication ou d'une ordonnance de protection, ou n'a pas l'autorité parentale : rien ne peut lui être rouvert.")
    } else if d.interdit {
        format!("{nom} fait l'objet d'une interdiction : tout est fermé. Cochez ce que vous rouvrez, en lecture seulement. Une nouvelle interdiction refermera tout.")
    } else {
        format!("{nom} voit les rubriques cochées. Décochez celles que vous fermez : les autres responsables ne changent pas.")
    }
}

/// Seules les rubriques modifiées partent, avec le motif ; sinon le message à afficher.
pub fn preparer_rubriques(
    avant: &[RubriqueLienDto],
    voulu: &[(String, bool)],
    motif: &str,
) -> Result<ReglerRubriquesBody, String> {
    let rubriques: Vec<ReglageRubrique> = voulu
        .iter()
        .filter(|(code, ouverte)| {
            avant
                .iter()
                .any(|r| r.code == *code && r.ouverte != *ouverte)
        })
        .map(|(code, ouverte)| ReglageRubrique {
            code: code.clone(),
            ouverte: *ouverte,
        })
        .collect();
    if rubriques.is_empty() {
        return Err("Vous n'avez rien changé.".into());
    }
    let motif = motif.trim();
    if motif.is_empty() || motif.chars().count() > 300 {
        return Err("Indiquez le motif, en 300 caractères au plus.".into());
    }
    Ok(ReglerRubriquesBody {
        rubriques,
        motif: motif.to_string(),
    })
}

/// Règle en vigueur pour un responsable visé par une interdiction.
pub fn phrase_reglage_interdit(r: &ReglageResponsableInterditDto) -> String {
    if r.lit_scolarite {
        let motif = r.motif.as_deref().unwrap_or("non précisé");
        format!("Il lit les notes et les bulletins de l'enfant s'il a l'autorité parentale. Motif : {motif}.")
    } else {
        "Il ne lit aucune information sur l'enfant ni sur l'autre parent.".to_string()
    }
}

/// Corps à envoyer, ou le message à afficher : ouvrir demande un motif (le serveur le revérifie).
pub fn preparer_reglage_interdit(
    lit_scolarite: bool,
    motif: &str,
) -> Result<ReglageResponsableInterditBody, String> {
    let motif = Some(motif.trim().to_string()).filter(|m| !m.is_empty());
    if lit_scolarite && motif.is_none() {
        return Err("Indiquez le motif pour ouvrir la lecture des notes.".to_string());
    }
    Ok(ReglageResponsableInterditBody {
        lit_scolarite,
        motif,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::{ResumeSectionsDto, SectionsDto};

    fn personne(prenom: Option<&str>) -> PersonneDto {
        PersonneDto {
            id: Uuid::from_u128(1),
            nom: "Potter".into(),
            prenom: prenom.map(Into::into),
            civilite: None,
            email: Some("lily@exemple.fr".into()),
            telephone: Some(" ".into()),
            telephone_2: None,
            adresse: None,
            a_compte: true,
            represente_eleve: false,
            fusionnee_dans: None,
        }
    }

    #[test]
    fn deux_foyers_de_meme_nom_se_distinguent() {
        let mut mere = resp();
        mere.foyer_id = Some(Uuid::from_u128(10));
        mere.foyer_libelle = Some("Foyer MARTIN".into());
        mere.personne = personne(Some("Inès"));
        let mut pere = resp();
        pere.foyer_id = Some(Uuid::from_u128(11));
        pere.foyer_libelle = Some("Foyer MARTIN".into());
        pere.personne = personne(Some("Marc"));
        let l = libelles_foyers(&[mere.clone(), pere]);
        assert_eq!(l[&Uuid::from_u128(10)], "Foyer MARTIN (Inès)");
        assert_eq!(l[&Uuid::from_u128(11)], "Foyer MARTIN (Marc)");
        // Un foyer unique garde son libellé.
        assert_eq!(
            libelles_foyers(&[mere])[&Uuid::from_u128(10)],
            "Foyer MARTIN"
        );
    }

    #[test]
    fn alerte_ne_pas_solliciter_dit_l_etat() {
        let mut p = ent_web_api::ProtectionFicheDto {
            personne_id: Uuid::from_u128(1),
            designation: "Marc Martin".into(),
            confirmee: false,
        };
        assert!(libelle_protection(&p).contains("à confirmer"));
        p.confirmee = true;
        assert!(libelle_protection(&p).contains("confirmé"));
    }

    fn resp() -> ResponsableDto {
        ResponsableDto {
            lien_id: Uuid::from_u128(2),
            eleve_id: Uuid::from_u128(3),
            personne: personne(Some("Lily")),
            foyer_id: None,
            foyer_libelle: None,
            lien: "mère".into(),
            autorite_parentale: true,
            garde: None,
            date_debut: None,
            date_fin: None,
            suspendu_le: None,
            suspension_motif: None,
            suspension_reference: None,
            actif: true,
            peut_voir_notes: true,
            peut_voir_vs: false,
            peut_justifier_absence: true,
            peut_autoriser_sorties: false,
            est_payeur: false,
            part_paiement: None,
            paie_seul: false,
            partage_finances: false,
            masque: vec![],
        }
    }

    fn jour() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 5).unwrap()
    }

    #[test]
    fn message_masque_explique_le_groupe_ferme() {
        let m = vec![
            MasquageDto {
                groupe: "F2".into(),
                libelle: "Adresses des responsables".into(),
                raison: "droit_manquant".into(),
                message: "Votre rôle n'ouvre pas cette information.".into(),
                action_a_demander: Some("responsables.adresses.lire".into()),
            },
            MasquageDto {
                groupe: "F4".into(),
                libelle: "Données protégées".into(),
                raison: "conflit_interet".into(),
                message: "Réservé à un collègue.".into(),
                action_a_demander: None,
            },
        ];
        let f2 = message_masque(&m, "F2").unwrap();
        assert!(f2.contains("Votre rôle") && f2.contains("responsables.adresses.lire"));
        assert_eq!(
            message_masque(&m, "F4").as_deref(),
            Some("Réservé à un collègue.")
        );
        assert_eq!(message_masque(&m, "F1"), None);
    }

    #[test]
    fn etat_des_liens() {
        let mut r = resp();
        assert_eq!(etat_lien(&r, jour()), EtatLien::Actif);
        r.date_fin = Some(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        r.actif = false;
        assert_eq!(etat_lien(&r, jour()), EtatLien::Termine);
        r.date_fin = None;
        r.date_debut = Some(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        assert_eq!(etat_lien(&r, jour()), EtatLien::AVenir);
        r.suspendu_le = Some(chrono::DateTime::from_timestamp(0, 0).unwrap());
        assert_eq!(etat_lien(&r, jour()), EtatLien::Suspendu);
    }

    #[test]
    fn libelles_et_coordonnees() {
        assert_eq!(nom_personne(&personne(Some("Lily"))), "Lily POTTER");
        assert_eq!(nom_personne(&personne(None)), "POTTER");
        assert_eq!(
            coordonnees(&personne(None)),
            vec!["lily@exemple.fr".to_string()]
        );
        assert_eq!(droits_du_lien(&resp()), vec!["notes", "justifier"]);
        assert_eq!(libelle_garde(Some("alternee")), "Garde alternée");
        assert_eq!(libelle_domaine("inconnu"), "Autre");
    }

    #[test]
    fn parts_des_payeurs() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(
            parts_payeurs(&[(a, "".into()), (b, "".into())]).unwrap(),
            vec![]
        );
        assert_eq!(
            parts_payeurs(&[(a, "60".into()), (b, " 40 % ".into())]).unwrap(),
            vec![(a, 60), (b, 40)]
        );
        assert!(parts_payeurs(&[(a, "60".into()), (b, "30".into())])
            .unwrap_err()
            .contains("90 %"));
        assert!(parts_payeurs(&[(a, "abc".into())]).is_err());
        assert!(parts_payeurs(&[(a, "150".into())]).is_err());
    }

    #[test]
    fn saisies_valides_et_invalides() {
        let mut s = SaisieResponsable {
            nom: " Potter ".into(),
            lien: "père".into(),
            ..Default::default()
        };
        let p = s.personne().unwrap();
        assert_eq!(p.nom, "Potter");
        assert_eq!(p.email, None, "parent sans e-mail accepté");
        s.email = "pas-une-adresse".into();
        assert!(s.personne().is_err());
        s.email = String::new();
        s.lien = " ".into();
        assert!(s.personne().is_err());
        assert!(valider_motif("  ").is_err());
        assert_eq!(valider_motif(" JAF 2026 ").unwrap(), "JAF 2026");
        assert!(contact_depuis("Dursley", "", "", "tante", true, vec![]).is_err());
        let c = contact_depuis("Dursley", "Pétunia", "01 02", "tante", true, vec![1]).unwrap();
        assert!(c.peut_recuperer && c.personne_id.is_none());
    }

    #[test]
    fn chronologie_et_sections() {
        let e = |d: &str| EntreeChronologieDto {
            quand: chrono::DateTime::from_timestamp(0, 0).unwrap(),
            source: "evenement".into(),
            domaine: d.into(),
            titre: "x".into(),
        };
        let l = vec![e("vie_scolaire"), e("dossier"), e("vie_scolaire")];
        assert_eq!(
            domaines_presents(&l),
            vec![("dossier".into(), 1), ("vie_scolaire".into(), 2)]
        );
        assert_eq!(filtrer_chronologie(&l, Some("dossier")).len(), 1);
        assert_eq!(filtrer_chronologie(&l, None).len(), 3);

        let mut f = FicheEleveDto {
            eleve_id: Uuid::nil(),
            nom: "Potter".into(),
            prenom: "Harry".into(),
            classe: None,
            regime: None,
            statut: "actif".into(),
            ine: None,
            date_naissance: None,
            age_ans: None,
            majeur: false,
            date_entree: None,
            date_sortie: None,
            sections: SectionsDto::default(),
            resume: ResumeSectionsDto::default(),
            responsables: vec![],
            contacts: vec![],
            actions: vec![],
            alertes: vec![],
            masques: vec![],
            masquages: vec![],
            interdictions: vec![],
            protections: vec![],
        };
        assert!(sections_accessibles(&f, false).is_empty());
        f.sections.vs = true;
        f.resume.carnet = 2;
        let s = sections_accessibles(&f, true);
        assert_eq!(s[0].lien, Some("/web/absences"));
        assert!(s[0].detail.contains("2 mots du carnet"));
        assert_eq!(
            sections_accessibles(&f, false)[0].lien,
            Some("/web/vie-scolaire")
        );
        assert!(!peut(&f.actions, ACTION_SUSPENDRE));
    }

    #[test]
    fn pieces_codes_et_libelles() {
        let codes: Vec<&str> = PIECES_IDENTITE.iter().map(|(c, _)| *c).collect();
        assert_eq!(
            codes,
            [
                "carte_identite",
                "passeport",
                "titre_sejour",
                "permis_conduire",
                "livret_famille",
                "autre"
            ]
        );
        assert_eq!(libelle_piece("passeport"), "Passeport");
        assert_eq!(libelle_piece("inconnu"), "inconnu");
        assert!(PIECES_IDENTITE.iter().all(|(_, l)| !l.trim().is_empty()));
    }

    #[test]
    fn guichet_exige_une_piece_de_la_liste_et_la_case() {
        assert!(piece_a_envoyer("", true).is_err());
        assert!(piece_a_envoyer("passeport", false).is_err());
        assert!(piece_a_envoyer("n'importe quoi", true).is_err());
        assert_eq!(piece_a_envoyer("passeport", true).unwrap(), "passeport");
    }

    #[test]
    fn la_confirmation_ne_transporte_que_le_type_de_piece() {
        // Aucun champ numéro ni copie : le corps ne contient que `piece`.
        let corps = serde_json::to_value(ent_types::dossier::ConfirmationGuichetBody {
            piece: "carte_identite".into(),
            confirmation_direction: false,
        })
        .unwrap();
        let champs: Vec<&String> = corps.as_object().unwrap().keys().collect();
        assert_eq!(champs, ["piece"]);
        assert!(PIECES_IDENTITE
            .iter()
            .all(|(c, l)| !c.contains("numero") && !l.to_lowercase().contains("numéro")));
        assert!(!CASE_VERIFICATION.to_lowercase().contains("numéro"));
    }

    #[test]
    fn demandes_en_attente_libelle_tri_et_message() {
        let d = |n: u128, t: i64, prenom: Option<&str>, source: &str| LienEnAttenteEleveDto {
            attente_id: Uuid::from_u128(n),
            personne_id: Uuid::from_u128(n),
            nom: "Martin".into(),
            prenom: prenom.map(Into::into),
            a_un_compte: false,
            lien: "mère".into(),
            source: source.into(),
            demande_le: chrono::DateTime::from_timestamp(t, 0).unwrap(),
        };
        assert_eq!(
            libelle_demande(&d(1, 0, Some("Léa"), "inscription")),
            "Léa MARTIN · mère (issue d'une inscription)"
        );
        assert_eq!(
            libelle_demande(&d(1, 0, None, "saisie")),
            "MARTIN · mère (saisie par l'établissement)"
        );
        let v = trier_demandes(vec![d(1, 20, None, "saisie"), d(2, 10, None, "saisie")]);
        assert_eq!(v[0].attente_id, Uuid::from_u128(2));
        assert!(message_guichet(true, "Léa").contains("confirmé"));
        assert!(message_guichet(false, "Léa").contains("déjà"));
    }

    #[test]
    fn aucun_s_accorde_avec_le_nom() {
        assert_eq!(pluriel_genre(0, "note", "notes", true), "aucune note");
        assert_eq!(pluriel(0, "incident", "incidents"), "aucun incident");
        assert_eq!(pluriel_genre(2, "option", "options", true), "2 options");
    }

    #[test]
    fn scolarite_libelles_et_resume() {
        assert_eq!(libelle_lien("pere"), "père");
        assert_eq!(libelle_lien("mère"), "mère");
        use chrono::NaiveDate;
        let d = NaiveDate::from_ymd_opt(2027, 9, 1);
        assert_eq!(
            resume_scolarite("a_venir", d),
            "Inscrit, entre à la rentrée — scolarisation à partir du 01/09/2027"
        );
        assert_eq!(
            resume_scolarite("scolarise", d),
            "Scolarisé — depuis le 01/09/2027"
        );
        assert_eq!(resume_scolarite("sorti", None), "Sorti de l'établissement");
        assert_eq!(libelle_etat_inscription("prevue"), "Prévue");
        let a = uuid::Uuid::from_u128(1);
        assert_eq!(
            libelle_annee(a, &[(a, "2027-2028".into())]),
            "Année 2027-2028"
        );
        assert_eq!(libelle_annee(a, &[]), "Année scolaire");
        assert!(!libelle_motif_entree("premiere_inscription").contains("_"));
    }

    #[test]
    fn payeurs_seuls_et_partage() {
        let id = Uuid::from_u128;
        let s = |n, part: &str, seul, partage| SaisiePayeur {
            lien_id: id(n),
            part: part.into(),
            seul,
            partage,
        };
        assert!(preparer_payeurs(&[s(1, "", false, true)]).is_err());
        let b = preparer_payeurs(&[
            s(1, "70", true, true),
            s(2, "30 %", false, false),
            s(3, "", true, true),
        ])
        .unwrap();
        let vus: Vec<_> = b
            .payeurs
            .iter()
            .map(|p| (p.lien_id, p.part, p.seul))
            .collect();
        assert_eq!(vus, [(id(1), 70, Some(true)), (id(2), 30, Some(false))]);
        assert_eq!(b.partages, Some(vec![id(3)]));
        let mut r = resp();
        assert_eq!(mention_payeur(&r), None);
        r.partage_finances = true;
        assert_eq!(mention_payeur(&r).unwrap(), "voit les factures du foyer");
        (r.est_payeur, r.paie_seul, r.part_paiement) = (true, true, Some(70));
        assert_eq!(mention_payeur(&r).unwrap(), "payeur 70 %, paie seul");
    }

    #[test]
    fn seules_les_rubriques_changees_partent_avec_un_motif() {
        let avant: Vec<RubriqueLienDto> =
            [("notes", true), ("messagerie", true), ("cahier", false)]
                .map(|(code, ouverte)| RubriqueLienDto {
                    code: code.into(),
                    libelle: code.into(),
                    ouverte,
                    motif: None,
                    decide_le: None,
                })
                .into();
        let voulu = |n, m, c| {
            vec![
                ("notes".to_string(), n),
                ("messagerie".to_string(), m),
                ("cahier".to_string(), c),
            ]
        };
        assert!(preparer_rubriques(&avant, &voulu(true, true, false), "motif").is_err());
        assert!(preparer_rubriques(&avant, &voulu(true, false, false), " ").is_err());
        let d =
            preparer_rubriques(&avant, &voulu(true, false, true), " Demande de la mère ").unwrap();
        let codes: Vec<(&str, bool)> = d
            .rubriques
            .iter()
            .map(|r| (r.code.as_str(), r.ouverte))
            .collect();
        assert_eq!(codes, [("messagerie", false), ("cahier", true)]);
        assert_eq!(d.motif, "Demande de la mère");
        let mut droits = RubriquesLienDto {
            lien_id: Uuid::nil(),
            interdit: true,
            verrouille: false,
            rubriques: avant,
        };
        assert!(phrase_rubriques(&droits, "M. X").contains("tout est fermé"));
        droits.verrouille = true;
        assert!(phrase_rubriques(&droits, "M. X").contains("rien ne peut"));
    }

    #[test]
    fn ouvrir_les_notes_a_un_responsable_interdit_demande_un_motif() {
        assert!(preparer_reglage_interdit(true, "  ").is_err());
        assert_eq!(
            preparer_reglage_interdit(true, " Décision du juge ")
                .unwrap()
                .motif
                .as_deref(),
            Some("Décision du juge")
        );
        assert!(preparer_reglage_interdit(false, "")
            .unwrap()
            .motif
            .is_none());
        let ferme = ReglageResponsableInterditDto {
            lit_scolarite: false,
            motif: None,
            modifie_le: None,
        };
        assert!(phrase_reglage_interdit(&ferme).contains("aucune information"));
    }

    #[test]
    fn interdiction_complete_ou_refusee() {
        let mut s = SaisieInterdiction {
            nom_libre: "Paul Martin".into(),
            objets: vec!["remise"],
            fondement: "decision_justice".into(),
            consigne: "Appeler la direction.".into(),
            ..Default::default()
        };
        let b = corps_interdiction(&s).expect("saisie complète");
        assert_eq!(b.personne_libelle.as_deref(), Some("Paul Martin"));
        assert_eq!(b.personne_id, None);
        assert_eq!(b.motif, None);
        // Une personne de la fiche l'emporte sur le nom tapé.
        s.personne = Uuid::from_u128(3).to_string();
        let b = corps_interdiction(&s).expect("personne de la fiche");
        assert_eq!(b.personne_id, Some(Uuid::from_u128(3)));
        assert_eq!(b.personne_libelle, None);
        s.du = "2027-02-02".into();
        s.au = "2027-02-01".into();
        assert!(corps_interdiction(&s).is_err());
        s.au.clear();
        s.objets.clear();
        assert!(corps_interdiction(&s).is_err());
        assert_eq!(libelle_objet_interdiction("visite"), "Pas de visite");
    }
}
