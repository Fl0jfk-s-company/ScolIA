//! Socle 23, lot B5 : les quatre trames prêtes du bulletin (D-023, `23_BULLETINS.md` §10.1).
//!
//! Fonction **pure** : un modèle de bulletin (déjà calculé, déjà filtré par les droits) entre,
//! un PDF déterministe sort, rendu par la brique `ent-pdf` (police incorporée : « Nguyễn »,
//! « Œdipe » restent lisibles, ce que l'ancien rendu perdait, BD14). Aucune lecture en base,
//! aucune écriture, aucune migration : le lot B6 (génération, contrôle, publication) appelle
//! ces fonctions avec l'instantané du 21, les synthèses du 22 et l'examen du conseil du lot B4.
//!
//! Garanties tenues **par le type** (le modèle n'a pas de champ pour cela) :
//! * aucune sanction (R-V32) : pas de champ « discipline », seulement des mentions du conseil ;
//! * aucune mention financière (R-V33) ;
//! * aucune adresse de destinataire (une adresse est le travail du courrier, lot B6) ;
//! * prénom d'usage imprimé à la place de l'état civil (R-V36) ; l'état civil sert à la LSU,
//!   la LSL et les tiers, jamais ici.
//!
//! Garanties tenues **par le rendu** : rubrique « accompagnements » imprimée dans le seul
//! exemplaire de la famille (R-V37) ; moyenne du groupe et min/max masqués sous 5 élèves
//! (R-V30) ; aucune troncature silencieuse (un texte trop long est refusé, jamais coupé) ;
//! glossaire en ligne limité aux termes réellement imprimés (M-640) ; bilan de fin de cycle
//! refusé s'il n'est pas visé (CC-28).
//!
//! Limite assumée : le moteur maison n'écrit pas encore de PDF/A ni de PDF balisé (PDF/UA) ;
//! la version accessible reste la vue en ligne. Voir `23_BULLETINS_B5_LIVRAISON.md`.

use crate::pdf_commun;
use chrono::NaiveDate;
use ent_pdf::{Align, Colonne, Document, Ligne, Police, Tableau};
use sha2::{Digest, Sha256};

/// Sous cet effectif, la moyenne du groupe, le minimum et le maximum ne sont jamais imprimés.
pub const SEUIL_STATS_GROUPE: usize = 5;
// Bornes au moins égales à ce que la saisie accepte (appréciation de conseil : 2 000 caractères).
pub const MAX_APPRECIATION_ENSEIGNEMENT: usize = 1500;
pub const MAX_APPRECIATION_GENERALE: usize = 4500;
pub const MAX_APPRECIATION_CPE: usize = 500;
pub const MAX_ELEMENTS_PROGRAMME: usize = 8;
// La saisie des éléments travaillés accepte 600 caractères, et chaque retour à la ligne s'imprime « ; » (trois
// caractères) : un texte accepté à la saisie doit toujours s'imprimer.
pub const MAX_LIBELLE_ELEMENT: usize = 1800;
pub const MAX_APPRECIATION_PROJET: usize = 300;
pub const MAX_APPRECIATION_TUTEUR: usize = 400;
/// Borne des textes courts (mentions, libellés, adresses, attestations, domaines…).
pub const MAX_TEXTE_COURT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trame {
    College,
    LyceeGeneralTechno,
    LyceePro,
    SansNote,
}

impl Trame {
    pub fn code(self) -> &'static str {
        match self {
            Trame::College => "college",
            Trame::LyceeGeneralTechno => "lycee_gt",
            Trame::LyceePro => "lycee_pro",
            Trame::SansNote => "sans_note",
        }
    }
    pub fn depuis_code(c: &str) -> Option<Trame> {
        Some(match c {
            "college" => Trame::College,
            "lycee_gt" => Trame::LyceeGeneralTechno,
            "lycee_pro" => Trame::LyceePro,
            "sans_note" => Trame::SansNote,
            _ => return None,
        })
    }
    fn titre(self) -> &'static str {
        match self {
            Trame::College => "Bilan périodique",
            Trame::LyceeGeneralTechno | Trame::LyceePro => "Bulletin scolaire",
            Trame::SansNote => "Bilan de la période",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatutScolaire {
    Scolaire,
    Apprenti,
}

/// Qui lit cet exemplaire : détermine ce qui s'imprime (R-V37, aperçu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exemplaire {
    Famille,
    Eleve,
    /// Aperçu du professeur principal ou de la direction : bandeau « non publié » à chaque page.
    Apercu,
}

#[derive(Debug, Clone)]
pub struct Etablissement {
    pub nom: String,
    pub adresse: Vec<String>,
    pub coordonnees: Option<String>,
    /// « Mme Martin, cheffe d'établissement » : imprimé sous le bulletin.
    pub signataire: Option<String>,
    /// Logo JPEG (le moteur ne décode pas : il l'incorpore tel quel).
    pub logo_jpeg: Option<Vec<u8>>,
    /// Allure des documents de l'établissement (style, couleur, logo, coordonnées). `None` : présentation simple.
    pub habillage: Option<ent_pdf::Habillage>,
}

#[derive(Debug, Clone)]
pub struct IdentiteEleve {
    pub prenom_etat_civil: String,
    /// Prénom d'usage accepté par l'établissement : prime à l'impression (R-V36).
    pub prenom_usage: Option<String>,
    pub nom: String,
    pub classe: String,
    pub statut: StatutScolaire,
}

impl IdentiteEleve {
    pub fn prenom_imprime(&self) -> &str {
        match self.prenom_usage.as_deref().map(str::trim) {
            Some(p) if !p.is_empty() => p,
            _ => self.prenom_etat_civil.trim(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Resultat {
    Moyenne(f64),
    /// Positionnement en mots (collège sans note, trame « sans note »).
    Positionnement(String),
    EnAttente,
    Dispense,
    Absent,
    /// Pas de moyenne imprimée (aucune note, ou matière réglée « sans moyenne ») : « — », sans explication inventée.
    SansMoyenne,
}

/// Colonnes et lignes facultatives du bulletin, choisies par l'établissement. Ce qui n'est pas coché n'est ni
/// calculé ni imprimé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Affichage {
    pub coefficient: bool,
    pub moyenne_classe: bool,
    pub min_max: bool,
    pub evolution: bool,
}

impl Affichage {
    /// Présentation d'origine de chaque trame.
    pub fn pour(trame: Trame) -> Affichage {
        let lycee = trame == Trame::LyceeGeneralTechno;
        Affichage {
            coefficient: trame == Trame::LyceePro,
            moyenne_classe: lycee,
            min_max: lycee,
            evolution: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rubrique {
    Tronc,
    Specialite,
    Option,
    General,
    Professionnel,
}

impl Rubrique {
    fn libelle(self) -> &'static str {
        match self {
            Rubrique::Tronc => "Enseignements communs",
            Rubrique::Specialite => "Enseignements de spécialité",
            Rubrique::Option => "Options",
            Rubrique::General => "Enseignements généraux",
            Rubrique::Professionnel => "Enseignements professionnels",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StatsGroupe {
    pub effectif: usize,
    pub moyenne: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct Enseignement {
    pub libelle: String,
    pub rubrique: Rubrique,
    pub coefficient: Option<f64>,
    pub resultat: Resultat,
    pub groupe: Option<StatsGroupe>,
    pub appreciation: Option<String>,
    /// Éléments du programme travaillés (socle 22) : collège et trame sans note.
    pub elements_programme: Vec<String>,
    /// Synthèse de compétences de la période, en mots.
    pub synthese_competences: Option<String>,
    /// Évaluations non rendues par l'élève sur la période (lycée).
    pub evaluations_non_rendues: Option<u32>,
    /// Nom du professeur, imprimé après le libellé.
    pub professeur: Option<String>,
    /// Regroupement de l'établissement (« Langues ») : remplace celui de la rubrique.
    pub regroupement: Option<String>,
    /// Écart avec la période précédente.
    pub evolution: Option<f64>,
    /// Moyenne de l'année dans l'enseignement (dernier bulletin, case cochée).
    pub moyenne_annuelle: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct VieScolaire {
    pub demi_journees_justifiees: u32,
    pub demi_journees_non_justifiees: u32,
    pub retards: u32,
    pub appreciation_cpe: Option<String>,
    pub montrer_absences: bool,
    pub montrer_retards: bool,
}

#[derive(Debug, Clone)]
pub struct Projet {
    /// « EPI », « AP », « Parcours avenir », « Parcours éducatif de santé »…
    pub genre: String,
    pub intitule: String,
    pub appreciation: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Pfmp {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub lieu: String,
    /// Appréciation du tuteur **déjà validée** par l'équipe ; sinon rien ne s'imprime.
    pub appreciation_tuteur: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BilanCycle {
    pub cycle: String,
    /// (domaine du socle, niveau de maîtrise en mots).
    pub domaines: Vec<(String, String)>,
    /// Visé par le chef d'établissement : sans visa, la trame refuse de l'imprimer (CC-28).
    pub vise: bool,
}

#[derive(Debug, Clone)]
pub struct ParoleConseil {
    pub appreciation_generale: Option<String>,
    /// Libellés choisis (plusieurs possibles, Q-BU3) : jamais un avertissement (R. 511-13).
    pub mentions: Vec<String>,
    /// Rappel de l'avis pour l'examen, une fois visé (1ʳᵉ et terminale, 3ᵉ trimestre).
    pub rappel_avis_examen: Option<String>,
    pub decision: Option<String>,
    pub avis_orientation: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BulletinTrame {
    pub trame: Trame,
    pub etablissement: Etablissement,
    pub eleve: IdentiteEleve,
    pub annee_scolaire: String,
    pub periode: String,
    pub date_edition: NaiveDate,
    pub version: u32,
    pub enseignements: Vec<Enseignement>,
    pub vie_scolaire: Option<VieScolaire>,
    pub projets: Vec<Projet>,
    pub pfmp: Vec<Pfmp>,
    /// Libellés du socle 35, imprimés dans le seul exemplaire famille (R-V37).
    pub accompagnements: Vec<String>,
    pub bilan_cycle: Option<BilanCycle>,
    pub attestations: Vec<String>,
    pub conseil: Option<ParoleConseil>,
    pub moyenne_generale: Option<f64>,
    /// Moyenne générale de l'année (dernier bulletin, case cochée).
    pub moyenne_generale_annuelle: Option<f64>,
    pub affichage: Affichage,
    pub moyenne_generale_classe: Option<f64>,
    pub evolution_generale: Option<f64>,
    /// (rang, effectif classé).
    pub rang: Option<(u32, u32)>,
    pub professeur_principal: Option<String>,
    pub phrase_pied: Option<String>,
    /// « Duplicata délivré le … », « Bulletin rectifié ».
    pub mention_document: Option<String>,
    pub motif_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurTrame {
    AucunEnseignement,
    LibelleVide(&'static str),
    TexteTropLong {
        champ: &'static str,
        max: usize,
        actuel: usize,
    },
    TropElementsProgramme {
        enseignement: String,
        max: usize,
    },
    BilanCycleNonVise,
    ResultatIncompatible {
        enseignement: String,
        trame: &'static str,
    },
    NombreInvalide(&'static str),
    PeriodeInversee,
}

impl std::fmt::Display for ErreurTrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErreurTrame::AucunEnseignement => write!(f, "bulletin sans enseignement"),
            ErreurTrame::LibelleVide(c) => write!(f, "{c} : libellé vide"),
            ErreurTrame::TexteTropLong { champ, max, actuel } => {
                write!(
                    f,
                    "{champ} : {actuel} caractères pour {max} au plus (jamais coupé en silence)"
                )
            }
            ErreurTrame::TropElementsProgramme { enseignement, max } => {
                write!(f, "{enseignement} : plus de {max} éléments du programme")
            }
            ErreurTrame::NombreInvalide(c) => write!(f, "{c} : nombre invalide"),
            ErreurTrame::PeriodeInversee => write!(f, "période de formation : fin avant le début"),
            ErreurTrame::BilanCycleNonVise => {
                write!(f, "bilan de fin de cycle non visé : il ne s'imprime pas")
            }
            ErreurTrame::ResultatIncompatible {
                enseignement,
                trame,
            } => {
                write!(
                    f,
                    "{enseignement} : ce type de résultat n'existe pas dans la trame {trame}"
                )
            }
        }
    }
}
impl std::error::Error for ErreurTrame {}

fn court(champ: &'static str, t: &str, e: &mut Vec<ErreurTrame>) {
    if long(t) > MAX_TEXTE_COURT {
        e.push(ErreurTrame::TexteTropLong {
            champ,
            max: MAX_TEXTE_COURT,
            actuel: long(t),
        });
    }
}

fn fini(champ: &'static str, x: Option<f64>, e: &mut Vec<ErreurTrame>) {
    if x.is_some_and(|v| !v.is_finite()) {
        e.push(ErreurTrame::NombreInvalide(champ));
    }
}

#[derive(Debug, Clone)]
pub struct RenduBulletin {
    pub pdf: Vec<u8>,
    /// SHA-256 du PDF, en hexadécimal (déterministe : même modèle, même empreinte).
    pub empreinte: String,
    /// Avertissements du moteur (glyphe absent…), sans donnée nominative.
    pub avertissements: Vec<String>,
}

fn long(t: &str) -> usize {
    t.chars().count()
}

fn borne(champ: &'static str, t: &Option<String>, max: usize, e: &mut Vec<ErreurTrame>) {
    if let Some(t) = t {
        if long(t) > max {
            e.push(ErreurTrame::TexteTropLong {
                champ,
                max,
                actuel: long(t),
            });
        }
    }
}

/// Toutes les erreurs d'un coup (le contrôle avant publication, lot B6, les range en bloquants).
pub fn valider(b: &BulletinTrame) -> Vec<ErreurTrame> {
    let mut e = Vec::new();
    if b.enseignements.is_empty() {
        e.push(ErreurTrame::AucunEnseignement);
    }
    if b.etablissement.nom.trim().is_empty() {
        e.push(ErreurTrame::LibelleVide("établissement"));
    }
    if b.eleve.nom.trim().is_empty() || b.eleve.prenom_imprime().is_empty() {
        e.push(ErreurTrame::LibelleVide("élève"));
    }
    for x in &b.enseignements {
        if x.libelle.trim().is_empty() {
            e.push(ErreurTrame::LibelleVide("enseignement"));
        }
        borne(
            "appréciation d'enseignement",
            &x.appreciation,
            MAX_APPRECIATION_ENSEIGNEMENT,
            &mut e,
        );
        if x.elements_programme.len() > MAX_ELEMENTS_PROGRAMME {
            e.push(ErreurTrame::TropElementsProgramme {
                enseignement: x.libelle.clone(),
                max: MAX_ELEMENTS_PROGRAMME,
            });
        }
        for el in &x.elements_programme {
            if long(el) > MAX_LIBELLE_ELEMENT {
                e.push(ErreurTrame::TexteTropLong {
                    champ: "élément du programme",
                    max: MAX_LIBELLE_ELEMENT,
                    actuel: long(el),
                });
            }
        }
        let incompatible = matches!(
            (&x.resultat, b.trame),
            (Resultat::Moyenne(_), Trame::SansNote)
                | (
                    Resultat::Positionnement(_),
                    Trame::LyceeGeneralTechno | Trame::LyceePro
                )
        );
        if incompatible {
            e.push(ErreurTrame::ResultatIncompatible {
                enseignement: x.libelle.clone(),
                trame: b.trame.code(),
            });
        }
    }
    if let Some(v) = &b.vie_scolaire {
        borne(
            "appréciation de la CPE",
            &v.appreciation_cpe,
            MAX_APPRECIATION_CPE,
            &mut e,
        );
    }
    if let Some(c) = &b.conseil {
        borne(
            "appréciation générale",
            &c.appreciation_generale,
            MAX_APPRECIATION_GENERALE,
            &mut e,
        );
    }
    for p in &b.projets {
        borne(
            "appréciation de projet",
            &p.appreciation,
            MAX_APPRECIATION_PROJET,
            &mut e,
        );
    }
    for p in &b.pfmp {
        borne(
            "appréciation du tuteur",
            &p.appreciation_tuteur,
            MAX_APPRECIATION_TUTEUR,
            &mut e,
        );
    }
    for l in b
        .etablissement
        .adresse
        .iter()
        .chain(&b.etablissement.coordonnees)
    {
        court("adresse de l'établissement", l, &mut e);
    }
    if let Some(s) = &b.etablissement.signataire {
        court("signataire", s, &mut e);
    }
    for a in b.attestations.iter().chain(&b.accompagnements) {
        court("attestation ou accompagnement", a, &mut e);
    }
    if let Some(c) = &b.conseil {
        for m in &c.mentions {
            court("mention", m, &mut e);
        }
        if let Some(r) = &c.rappel_avis_examen {
            court("avis pour l'examen", r, &mut e);
        }
    }
    for p in &b.projets {
        court("projet", &p.genre, &mut e);
        court("projet", &p.intitule, &mut e);
    }
    for p in &b.pfmp {
        court("lieu de PFMP", &p.lieu, &mut e);
        if p.au < p.du {
            e.push(ErreurTrame::PeriodeInversee);
        }
    }
    if let Some(bc) = &b.bilan_cycle {
        court("cycle", &bc.cycle, &mut e);
        for (a, n) in &bc.domaines {
            court("domaine du socle", a, &mut e);
            court("niveau de maîtrise", n, &mut e);
        }
    }
    fini("moyenne générale", b.moyenne_generale, &mut e);
    fini("moyenne de l'année", b.moyenne_generale_annuelle, &mut e);
    fini("moyenne générale de la classe", b.moyenne_generale_classe, &mut e);
    for t in b.professeur_principal.iter().chain(&b.phrase_pied) {
        court("professeur principal ou phrase de bas de page", t, &mut e);
    }
    for x in &b.enseignements {
        fini("coefficient", x.coefficient, &mut e);
        fini("moyenne de l'année", x.moyenne_annuelle, &mut e);
        if let Resultat::Moyenne(m) = x.resultat {
            fini("moyenne", Some(m), &mut e);
        }
        if let Resultat::Positionnement(p) = &x.resultat {
            court("positionnement", p, &mut e);
        }
        if let Some(s) = &x.groupe {
            fini("moyenne du groupe", s.moyenne, &mut e);
            fini("minimum du groupe", s.min, &mut e);
            fini("maximum du groupe", s.max, &mut e);
        }
    }
    if b.bilan_cycle.as_ref().is_some_and(|c| !c.vise) {
        e.push(ErreurTrame::BilanCycleNonVise);
    }
    e
}

fn fr(x: f64) -> String {
    crate::evaluation::format_fr(x)
}

fn fr_opt(x: Option<f64>) -> String {
    x.map(fr).unwrap_or_else(|| "—".into())
}

fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Glossaire : n'explique que ce qui est imprimé (M-640).
#[derive(Default)]
struct Glossaire(Vec<(&'static str, &'static str)>);

impl Glossaire {
    fn note(&mut self, terme: &'static str, sens: &'static str) {
        if !self.0.iter().any(|(t, _)| *t == terme) {
            self.0.push((terme, sens));
        }
    }
}

fn texte_resultat(r: &Resultat, g: &mut Glossaire) -> String {
    match r {
        Resultat::Moyenne(m) => fr(*m),
        Resultat::Positionnement(p) => p.clone(),
        Resultat::EnAttente => {
            g.note(
                "En attente",
                "le résultat n'est pas encore arrêté par le professeur.",
            );
            "En attente".into()
        }
        Resultat::Dispense => {
            g.note(
                "Dispensé",
                "l'élève ne suit pas cet enseignement sur la période, sans effet sur la moyenne.",
            );
            "Dispensé".into()
        }
        Resultat::SansMoyenne => "—".into(),
        Resultat::Absent => {
            g.note(
                "Absent",
                "aucune évaluation passée sur la période : pas de moyenne.",
            );
            "Absent".into()
        }
    }
}

fn stats_visibles(s: &StatsGroupe) -> bool {
    s.effectif >= SEUIL_STATS_GROUPE
}

/// Rend le PDF. Refuse un modèle invalide (toutes les erreurs sont renvoyées) : jamais de bulletin tronqué.
pub fn rendre(
    b: &BulletinTrame,
    exemplaire: Exemplaire,
) -> Result<RenduBulletin, Vec<ErreurTrame>> {
    let erreurs = valider(b);
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    let e = &b.etablissement;
    let titre_doc = format!(
        "{} — {} {} — {}",
        b.trame.titre(),
        b.eleve.prenom_imprime(),
        b.eleve.nom,
        b.periode
    );
    let en_tete = if exemplaire == Exemplaire::Apercu {
        format!("APERÇU, non publié — {}", e.nom)
    } else {
        e.nom.clone()
    };
    let meta = || pdf_commun::meta(&titre_doc, Some(b.date_edition));
    let pied = pied_de(b);
    let mut d = match &e.habillage {
        // L'en-tête (nom, logo, coordonnées) est celui de l'habillage ; le pied garde la version du bulletin.
        Some(h) => {
            let mut d = Document::habille(meta(), h).avec_pied(&pied);
            if exemplaire == Exemplaire::Apercu {
                d.sous_titre("APERÇU, non publié");
            }
            d
        }
        None => {
            // Un logo illisible ne bloque pas le bulletin : l'en-tête texte reste.
            let avec_logo = e
                .logo_jpeg
                .as_ref()
                .and_then(|l| Document::new(meta()).avec_logo(l).ok());
            avec_logo
                .unwrap_or_else(|| Document::new(meta()))
                .avec_en_tete(&en_tete)
                .avec_pied(&pied)
        }
    };

    composer(&mut d, b, exemplaire);
    let (pdf, avertissements) = d.octets_avec_avertissements();
    let empreinte = Sha256::digest(&pdf)
        .iter()
        .map(|o| format!("{o:02x}"))
        .collect();
    Ok(RenduBulletin {
        pdf,
        empreinte,
        avertissements,
    })
}

/// Plusieurs bulletins d'un même établissement dans un seul fichier à imprimer, chacun sur sa page, avec son pied et
/// sa pagination (EVA-254). Même mise en page que le bulletin seul ; l'en-tête est celui du premier.
pub fn rendre_groupe(
    bulletins: &[BulletinTrame],
    exemplaire: Exemplaire,
) -> Result<Vec<u8>, Vec<ErreurTrame>> {
    let Some(premier) = bulletins.first() else {
        return Ok(Vec::new());
    };
    for b in bulletins {
        let erreurs = valider(b);
        if !erreurs.is_empty() {
            return Err(erreurs);
        }
    }
    let e = &premier.etablissement;
    let meta = pdf_commun::meta("Bulletins à imprimer", Some(premier.date_edition));
    let mut d = match &e.habillage {
        Some(h) => Document::habille(meta, h),
        None => Document::new(meta).avec_en_tete(&e.nom),
    }
    .avec_pied(&pied_de(premier));
    for (i, b) in bulletins.iter().enumerate() {
        if i > 0 {
            d.nouvelle_section_avec_pied(&pied_de(b));
        }
        composer(&mut d, b, exemplaire);
    }
    Ok(d.octets())
}

fn pied_de(b: &BulletinTrame) -> String {
    let e = &b.etablissement;
    let pied = format!("{} — {} — version {}", e.nom, b.periode, b.version);
    match e.habillage.as_ref().map(|h| h.mentions_pied.trim()) {
        Some(m) if !m.is_empty() => format!("{pied} — {m}"),
        _ => pied,
    }
}

fn composer(d: &mut Document, b: &BulletinTrame, exemplaire: Exemplaire) {
    let e = &b.etablissement;
    let mut g = Glossaire::default();

    d.titre(b.trame.titre());
    d.paragraphe(&format!(
        "{} — année scolaire {}",
        b.periode, b.annee_scolaire
    ));
    let qualite = match b.eleve.statut {
        StatutScolaire::Scolaire => "Élève",
        StatutScolaire::Apprenti => "Apprenti",
    };
    d.texte(
        &format!("{qualite} : {} {}", b.eleve.prenom_imprime(), b.eleve.nom),
        Police::HelveticaGras,
        12.0,
        Align::Gauche,
    );
    d.paragraphe(&format!("Classe : {}", b.eleve.classe));
    if let Some(pp) = &b.professeur_principal {
        d.paragraphe(&format!("Professeur principal : {pp}"));
    }
    for l in e.adresse.iter().filter(|_| e.habillage.is_none()) {
        d.texte(l, Police::Helvetica, 9.0, Align::Droite);
    }
    if let Some(c) = e.coordonnees.as_ref().filter(|_| e.habillage.is_none()) {
        d.texte(c, Police::Helvetica, 9.0, Align::Droite);
    }
    d.filet();
    if let Some(m) = &b.mention_document {
        d.sous_titre(m);
    }
    if let Some(m) = &b.motif_version {
        d.paragraphe(&format!("Motif de la nouvelle version : {m}"));
    }

    match b.trame {
        Trame::SansNote => enseignements_sans_note(d, b, &mut g),
        _ => enseignements_notes(d, b, &mut g),
    }

    if !b.projets.is_empty() {
        d.sous_titre("Projets et parcours");
        for p in &b.projets {
            d.texte(
                &format!("{} — {}", p.genre, p.intitule),
                Police::HelveticaGras,
                10.0,
                Align::Gauche,
            );
            if let Some(a) = &p.appreciation {
                d.paragraphe(a);
            }
        }
    }
    if !b.pfmp.is_empty() {
        // « PFMP » est le nom de la voie professionnelle ; ailleurs, ce sont des stages.
        d.sous_titre(if b.trame == Trame::LyceePro {
            "Périodes de formation en milieu professionnel"
        } else {
            "Stages"
        });
        for p in &b.pfmp {
            d.texte(
                &format!("Du {} au {} — {}", jour(p.du), jour(p.au), p.lieu),
                Police::HelveticaGras,
                10.0,
                Align::Gauche,
            );
            if let Some(a) = &p.appreciation_tuteur {
                d.paragraphe(&format!("Appréciation du tuteur : {a}"));
            }
        }
    }
    if let Some(v) = &b.vie_scolaire {
        d.sous_titre("Vie scolaire");
        g.note(
            "Demi-journées",
            "les absences sont comptées en demi-journées ; « justifiées » : motif accepté par l'établissement.",
        );
        let mut lignes = Vec::new();
        if v.montrer_absences {
            lignes.push(format!(
                "Demi-journées d'absence : {} justifiée(s), {} non justifiée(s)",
                v.demi_journees_justifiees, v.demi_journees_non_justifiees
            ));
        }
        if v.montrer_retards {
            lignes.push(format!("Retards : {}", v.retards));
        }
        d.paragraphe(&lignes.join(" · "));
        if let Some(a) = &v.appreciation_cpe {
            d.paragraphe(&format!("Appréciation de la vie scolaire : {a}"));
        }
    }
    if let Some(bc) = &b.bilan_cycle {
        d.sous_titre(&format!("Bilan de fin de cycle — {}", bc.cycle));
        let mut t = Tableau::new(vec![
            Colonne::new("Domaine du socle commun", 5.0, Align::Gauche),
            Colonne::new("Niveau de maîtrise", 3.0, Align::Gauche),
        ]);
        for (dom, niv) in &bc.domaines {
            t.lignes.push(Ligne::new(vec![dom.clone(), niv.clone()]));
        }
        d.tableau(&t);
    }
    if !b.attestations.is_empty() {
        d.sous_titre("Attestations obtenues");
        for a in &b.attestations {
            d.paragraphe(&format!("· {a}"));
        }
    }
    // R-V37 : « accompagnements » seulement dans l'exemplaire de la famille.
    if exemplaire == Exemplaire::Famille && !b.accompagnements.is_empty() {
        d.sous_titre("Accompagnements");
        d.paragraphe(&b.accompagnements.join(" · "));
    }
    if b.conseil.is_some() {
        d.sous_titre("Appréciation générale et conseil de classe");
    } else if b.moyenne_generale.is_some() || b.moyenne_generale_annuelle.is_some() || b.rang.is_some() {
        d.sous_titre("Moyenne générale");
    }
    if let Some(m) = b.moyenne_generale {
        let mut valeur = fr(m);
        if let Some(x) = b.evolution_generale.filter(|_| b.affichage.evolution) {
            valeur.push_str(&format!(" ({})", ecart(x)));
        }
        d.ligne_droite("Moyenne générale", &valeur, true);
    }
    if let Some(m) = b.moyenne_generale_annuelle {
        d.ligne_droite("Moyenne de l'année", &fr(m), false);
    }
    if let Some(m) = b.moyenne_generale_classe {
        d.ligne_droite("Moyenne générale de la classe", &fr(m), false);
    }
    if let Some((r, n)) = b.rang {
        d.ligne_droite("Rang", &format!("{r} sur {n}"), false);
    }
    if let Some(c) = &b.conseil {
        if let Some(a) = &c.appreciation_generale {
            d.paragraphe(a);
        }
        if !c.mentions.is_empty() {
            g.note(
                "Mention",
                "distinction ou mise en garde décidée par le conseil de classe.",
            );
            d.paragraphe(&format!("Mention(s) : {}", c.mentions.join(" · ")));
        }
        if let Some(x) = &c.decision {
            d.paragraphe(&format!("Décision : {x}"));
        }
        if let Some(a) = &c.avis_orientation {
            d.paragraphe(&format!("Avis d'orientation : {a}"));
        }
        if let Some(r) = &c.rappel_avis_examen {
            d.paragraphe(&format!("Avis pour l'examen : {r}"));
        }
    }

    if let Some(s) = &e.signataire {
        d.espace(14.0);
        d.texte(s, Police::Helvetica, 10.0, Align::Droite);
    }
    if !g.0.is_empty() {
        // En un seul bloc compact : la légende ne doit pas, à elle seule, faire passer le bulletin sur une 2e page.
        let legende: Vec<String> = g.0.iter().map(|(t, s)| format!("{t} : {s}")).collect();
        d.espace(8.0);
        d.texte(
            &format!("Pour comprendre ce document. {}", legende.join(" ")),
            Police::Helvetica,
            7.5,
            Align::Gauche,
        );
    }

    if let Some(p) = &b.phrase_pied {
        d.espace(8.0);
        d.paragraphe(p);
    }
}

fn ecart(x: f64) -> String {
    if x > 0.0 {
        format!("+{}", fr(x))
    } else if x < 0.0 {
        format!("−{}", fr(-x))
    } else {
        "=".into()
    }
}

/// Regroupements dans l'ordre de première apparition : celui de l'établissement, sinon la rubrique de la trame.
fn par_groupe(b: &BulletinTrame) -> Vec<(String, Vec<&Enseignement>)> {
    let mut v: Vec<(String, Vec<&Enseignement>)> = Vec::new();
    for x in &b.enseignements {
        let titre = x.regroupement.clone().unwrap_or_else(|| {
            if b.trame == Trame::College {
                "Enseignements".into()
            } else {
                x.rubrique.libelle().into()
            }
        });
        match v.iter_mut().find(|(t, _)| *t == titre) {
            Some((_, l)) => l.push(x),
            None => v.push((titre, vec![x])),
        }
    }
    v
}

fn libelle_avec_professeur(x: &Enseignement) -> String {
    match &x.professeur {
        Some(p) => format!("{} ({p})", x.libelle),
        None => x.libelle.clone(),
    }
}

/// Tableau des trames notées : les colonnes suivent les cases cochées.
fn enseignements_notes(d: &mut Document, b: &BulletinTrame, g: &mut Glossaire) {
    let a = b.affichage;
    let college = b.trame == Trame::College;
    let annee = b.enseignements.iter().any(|x| x.moyenne_annuelle.is_some());
    // Avec au moins quatre colonnes facultatives (coefficient, évolution, classe, minimum, maximum), la largeur manque :
    // la moyenne de l'année s'écrit alors au début de la colonne d'appréciation au lieu d'avoir sa propre colonne.
    let facultatives = usize::from(a.coefficient)
        + usize::from(a.evolution)
        + usize::from(a.moyenne_classe)
        + 2 * usize::from(a.min_max);
    let colonne_annee = annee && facultatives < 4;
    for (titre, liste) in par_groupe(b) {
        d.sous_titre(&titre);
        let mut colonnes = vec![Colonne::new("Enseignement", 3.0, Align::Gauche)];
        if a.coefficient {
            colonnes.push(Colonne::new("Coef.", 1.0, Align::Droite));
        }
        colonnes.push(Colonne::new(
            if college { "Résultat" } else { "Élève" },
            if college { 1.8 } else { 1.2 },
            Align::Droite,
        ));
        if a.evolution {
            colonnes.push(Colonne::new("Évol.", 1.1, Align::Droite));
        }
        if colonne_annee {
            colonnes.push(Colonne::new("Année", 1.2, Align::Droite));
        }
        if a.moyenne_classe {
            colonnes.push(Colonne::new("Classe", 1.2, Align::Droite));
        }
        if a.min_max {
            colonnes.push(Colonne::new("Min.", 1.0, Align::Droite));
            colonnes.push(Colonne::new("Max.", 1.0, Align::Droite));
        }
        colonnes.push(Colonne::new(
            if college {
                "Éléments travaillés et appréciation"
            } else {
                "Appréciation"
            },
            5.4,
            Align::Gauche,
        ));
        let mut t = Tableau::new(colonnes);
        for x in liste {
            let mut corps = String::new();
            if let Some(m) = x.moyenne_annuelle.filter(|_| !colonne_annee) {
                corps.push_str(&format!("Année : {}. ", fr(m)));
            }
            if !x.elements_programme.is_empty() {
                corps.push_str(&format!("Travaillé : {}.", x.elements_programme.join(" ; ")));
            }
            if let Some(s) = &x.synthese_competences {
                if !corps.is_empty() {
                    corps.push(' ');
                }
                corps.push_str(&format!("Compétences : {s}."));
            }
            if let Some(ap) = &x.appreciation {
                if !corps.is_empty() {
                    corps.push(' ');
                }
                corps.push_str(ap);
            }
            if let Some(n) = x.evaluations_non_rendues.filter(|n| *n > 0) {
                if !corps.is_empty() {
                    corps.push(' ');
                }
                corps.push_str(&format!("({n} évaluation(s) non rendue(s))"));
            }
            let mut ligne = vec![libelle_avec_professeur(x)];
            if a.coefficient {
                ligne.push(x.coefficient.map(fr).unwrap_or_else(|| "—".into()));
            }
            ligne.push(texte_resultat(&x.resultat, g));
            if a.evolution {
                ligne.push(x.evolution.map(ecart).unwrap_or_default());
            }
            if colonne_annee {
                ligne.push(fr_opt(x.moyenne_annuelle));
            }
            let stats = x.groupe.as_ref().filter(|s| stats_visibles(s));
            if (a.moyenne_classe || a.min_max) && x.groupe.as_ref().is_some_and(|s| !stats_visibles(s)) {
                g.note(
                    "—",
                    "statistique non communiquée : moins de 5 élèves, pour protéger chacun.",
                );
            }
            if a.moyenne_classe {
                ligne.push(fr_opt(stats.and_then(|s| s.moyenne)));
            }
            if a.min_max {
                ligne.push(fr_opt(stats.and_then(|s| s.min)));
                ligne.push(fr_opt(stats.and_then(|s| s.max)));
            }
            ligne.push(corps);
            t.lignes.push(Ligne::new(ligne));
        }
        d.tableau(&t);
    }
}

fn enseignements_sans_note(d: &mut Document, b: &BulletinTrame, g: &mut Glossaire) {
    d.sous_titre("Ce qui a été travaillé et où en est l'élève");
    for x in &b.enseignements {
        d.texte(
            &format!("{} — {}", libelle_avec_professeur(x), texte_resultat(&x.resultat, g)),
            Police::HelveticaGras,
            10.5,
            Align::Gauche,
        );
        if !x.elements_programme.is_empty() {
            d.paragraphe(&format!(
                "Travaillé : {}.",
                x.elements_programme.join(" ; ")
            ));
        }
        if let Some(s) = &x.synthese_competences {
            d.paragraphe(&format!("Compétences : {s}."));
        }
        if let Some(a) = &x.appreciation {
            d.paragraphe(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_pdf::releve::{texte_des_pages, verifier_structure};

    fn base(trame: Trame) -> BulletinTrame {
        BulletinTrame {
            trame,
            etablissement: Etablissement {
                nom: "Collège Saint-Joseph".into(),
                adresse: vec!["12 rue des Écoles".into(), "76000 Rouen".into()],
                coordonnees: Some("02 35 00 00 00".into()),
                signataire: Some("Mme Dupré, cheffe d'établissement".into()),
                logo_jpeg: None,
                habillage: None,
            },
            eleve: IdentiteEleve {
                prenom_etat_civil: "Thị".into(),
                prenom_usage: Some("Lucie".into()),
                nom: "Nguyễn".into(),
                classe: "4A".into(),
                statut: StatutScolaire::Scolaire,
            },
            annee_scolaire: "2026-2027".into(),
            periode: "1er trimestre".into(),
            date_edition: NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            version: 1,
            enseignements: vec![
                Enseignement {
                    libelle: "Français".into(),
                    rubrique: Rubrique::Tronc,
                    coefficient: Some(4.0),
                    resultat: Resultat::Moyenne(14.5),
                    groupe: Some(StatsGroupe {
                        effectif: 24,
                        moyenne: Some(11.2),
                        min: Some(4.0),
                        max: Some(18.5),
                    }),
                    appreciation: Some("Œuvre étudiée avec soin, des progrès à l'oral.".into()),
                    elements_programme: vec!["Lecture d'un récit".into()],
                    synthese_competences: None,
                    evaluations_non_rendues: Some(1),
                    professeur: None,
                    regroupement: None,
                    evolution: None,
                    moyenne_annuelle: None,
                },
                Enseignement {
                    libelle: "Physique-chimie".into(),
                    rubrique: Rubrique::Tronc,
                    coefficient: Some(2.0),
                    resultat: Resultat::EnAttente,
                    groupe: Some(StatsGroupe {
                        effectif: 3,
                        moyenne: Some(9.0),
                        min: Some(2.0),
                        max: Some(17.0),
                    }),
                    appreciation: None,
                    elements_programme: vec![],
                    synthese_competences: None,
                    evaluations_non_rendues: None,
                    professeur: None,
                    regroupement: None,
                    evolution: None,
                    moyenne_annuelle: None,
                },
            ],
            vie_scolaire: Some(VieScolaire {
                demi_journees_justifiees: 3,
                demi_journees_non_justifiees: 0,
                retards: 2,
                appreciation_cpe: Some("Assiduité satisfaisante.".into()),
                montrer_absences: true,
                montrer_retards: true,
            }),
            projets: vec![],
            pfmp: vec![],
            accompagnements: vec!["Aménagement : temps majoré".into()],
            bilan_cycle: None,
            attestations: vec![],
            conseil: Some(ParoleConseil {
                appreciation_generale: Some("Trimestre sérieux.".into()),
                mentions: vec!["Encouragements".into()],
                rappel_avis_examen: None,
                decision: None,
                avis_orientation: None,
            }),
            moyenne_generale: Some(13.25),
            affichage: Affichage::pour(trame),
            moyenne_generale_annuelle: None,
            moyenne_generale_classe: None,
            evolution_generale: None,
            rang: None,
            professeur_principal: None,
            phrase_pied: None,
            mention_document: None,
            motif_version: None,
        }
    }

    fn texte(b: &BulletinTrame, ex: Exemplaire) -> String {
        let r = rendre(b, ex).expect("rendu");
        verifier_structure(&r.pdf);
        texte_des_pages(&r.pdf).join("\n")
    }

    #[test]
    fn quatre_trames_se_rendent_sans_avertissement_du_moteur() {
        for t in [Trame::College, Trame::LyceeGeneralTechno, Trame::LyceePro] {
            let r = rendre(&base(t), Exemplaire::Famille).unwrap();
            assert!(
                r.avertissements.is_empty(),
                "{t:?} : {:?}",
                r.avertissements
            );
            verifier_structure(&r.pdf);
        }
        let mut sn = base(Trame::SansNote);
        for x in &mut sn.enseignements {
            x.resultat = Resultat::Positionnement("Satisfaisant".into());
        }
        let r = rendre(&sn, Exemplaire::Famille).unwrap();
        assert!(r.avertissements.is_empty());
    }

    #[test]
    fn prenom_d_usage_remplace_l_etat_civil_et_le_nom_garde_ses_accents() {
        let t = texte(&base(Trame::College), Exemplaire::Famille);
        assert!(t.contains("Lucie"), "{t}");
        assert!(
            !t.contains("Thị"),
            "l'état civil ne s'imprime pas sur le bulletin"
        );
        assert!(t.contains("Nguyễn"), "accents justes (BD14)");
        let mut b = base(Trame::College);
        b.eleve.prenom_usage = Some("  ".into());
        assert!(texte(&b, Exemplaire::Famille).contains("Thị"));
    }

    #[test]
    fn le_rendu_est_deterministe() {
        let a = rendre(&base(Trame::LyceeGeneralTechno), Exemplaire::Famille).unwrap();
        let b = rendre(&base(Trame::LyceeGeneralTechno), Exemplaire::Famille).unwrap();
        assert_eq!(a.pdf, b.pdf);
        assert_eq!(a.empreinte, b.empreinte);
        assert_eq!(a.empreinte.len(), 64);
    }

    #[test]
    fn statistiques_du_groupe_masquees_sous_cinq_eleves() {
        let t = texte(&base(Trame::LyceeGeneralTechno), Exemplaire::Famille);
        assert!(t.contains("11,2"), "groupe de 24 : moyenne visible");
        assert!(t.contains("18,5"));
        assert!(
            !t.contains("17"),
            "groupe de 3 : maximum jamais imprimé : {t}"
        );
        assert!(t.contains("moins de 5 élèves"));
    }

    #[test]
    fn accompagnements_seulement_dans_l_exemplaire_de_la_famille() {
        let b = base(Trame::College);
        assert!(texte(&b, Exemplaire::Famille).contains("temps majoré"));
        assert!(!texte(&b, Exemplaire::Eleve).contains("temps majoré"));
        assert!(!texte(&b, Exemplaire::Apercu).contains("temps majoré"));
    }

    #[test]
    fn apercu_porte_le_bandeau_non_publie() {
        let t = texte(&base(Trame::College), Exemplaire::Apercu);
        assert!(t.contains("non publié"));
        assert!(!texte(&base(Trame::College), Exemplaire::Famille).contains("non publié"));
    }

    #[test]
    fn jamais_de_sanction_ni_de_montant() {
        for tr in [Trame::College, Trame::LyceeGeneralTechno, Trame::LyceePro] {
            let t = texte(&base(tr), Exemplaire::Famille).to_lowercase();
            assert!(!t.contains("sanction"));
            assert!(!t.contains('€') && !t.contains("impayé") && !t.contains("facture"));
            assert!(!t.contains("exclusion"));
        }
    }

    #[test]
    fn un_texte_trop_long_est_refuse_jamais_coupe() {
        let mut b = base(Trame::College);
        b.enseignements[0].appreciation = Some("a".repeat(MAX_APPRECIATION_ENSEIGNEMENT + 1));
        let e = rendre(&b, Exemplaire::Famille).unwrap_err();
        assert!(matches!(
            e[0],
            ErreurTrame::TexteTropLong {
                max: MAX_APPRECIATION_ENSEIGNEMENT,
                ..
            }
        ));
        b.enseignements[0].appreciation = Some("a".repeat(MAX_APPRECIATION_ENSEIGNEMENT));
        assert!(rendre(&b, Exemplaire::Famille).is_ok());
    }

    #[test]
    fn bilan_de_fin_de_cycle_non_vise_ne_s_imprime_pas() {
        let mut b = base(Trame::College);
        b.bilan_cycle = Some(BilanCycle {
            cycle: "Cycle 4".into(),
            domaines: vec![("Langages".into(), "Maîtrise satisfaisante".into())],
            vise: false,
        });
        assert_eq!(
            rendre(&b, Exemplaire::Famille).unwrap_err(),
            vec![ErreurTrame::BilanCycleNonVise]
        );
        b.bilan_cycle.as_mut().unwrap().vise = true;
        let t = texte(&b, Exemplaire::Famille);
        assert!(t.contains("Maîtrise satisfaisante"));
    }

    #[test]
    fn resultat_incompatible_avec_la_trame() {
        let mut sn = base(Trame::SansNote);
        let e = rendre(&sn, Exemplaire::Famille).unwrap_err();
        assert!(e
            .iter()
            .any(|x| matches!(x, ErreurTrame::ResultatIncompatible { .. })));
        sn.trame = Trame::LyceePro;
        sn.enseignements[0].resultat = Resultat::Positionnement("Acquis".into());
        assert!(rendre(&sn, Exemplaire::Famille).is_err());
    }

    #[test]
    fn glossaire_limite_aux_termes_imprimes() {
        let t = texte(&base(Trame::College), Exemplaire::Famille);
        assert!(t.contains("En attente : "), "{t}");
        assert!(!t.contains("Dispensé :"));
    }

    #[test]
    fn pfmp_et_appreciation_du_tuteur_en_lycee_pro() {
        let mut b = base(Trame::LyceePro);
        b.pfmp = vec![Pfmp {
            du: NaiveDate::from_ymd_opt(2026, 11, 3).unwrap(),
            au: NaiveDate::from_ymd_opt(2026, 11, 28).unwrap(),
            lieu: "Garage Lefèvre, Élbeuf".into(),
            appreciation_tuteur: Some("Ponctuel et attentif.".into()),
        }];
        b.eleve.statut = StatutScolaire::Apprenti;
        let t = texte(&b, Exemplaire::Famille);
        assert!(t.contains("03/11/2026") && t.contains("Ponctuel et attentif."));
        assert!(t.contains("Apprenti"));
    }

    #[test]
    fn long_bulletin_passe_sur_plusieurs_pages_avec_les_accents() {
        let mut b = base(Trame::College);
        let modele = b.enseignements[0].clone();
        for i in 0..60 {
            let mut x = modele.clone();
            x.libelle = format!("Enseignement n° {i} — Œuvres");
            b.enseignements.push(x);
        }
        let r = rendre(&b, Exemplaire::Famille).unwrap();
        let pages = texte_des_pages(&r.pdf);
        assert!(pages.len() >= 2);
        assert!(pages.join("\n").contains("Œuvres"));
    }

    #[test]
    fn seuil_exactement_cinq_eleves() {
        let mut b = base(Trame::LyceeGeneralTechno);
        b.enseignements[1].groupe = Some(StatsGroupe {
            effectif: 5,
            moyenne: Some(9.0),
            min: Some(2.0),
            max: Some(17.5),
        });
        assert!(texte(&b, Exemplaire::Famille).contains("17,5"));
        b.enseignements[1].groupe = Some(StatsGroupe {
            effectif: 4,
            moyenne: Some(9.0),
            min: Some(2.0),
            max: Some(17.5),
        });
        assert!(!texte(&b, Exemplaire::Famille).contains("17,5"));
    }

    #[test]
    fn nombres_et_periodes_invalides_et_textes_courts_refuses() {
        let mut b = base(Trame::College);
        b.enseignements[0].resultat = Resultat::Moyenne(f64::NAN);
        b.conseil.as_mut().unwrap().mentions = vec!["m".repeat(MAX_TEXTE_COURT + 1)];
        let e = valider(&b);
        assert!(e.contains(&ErreurTrame::NombreInvalide("moyenne")));
        assert!(e.iter().any(|x| matches!(
            x,
            ErreurTrame::TexteTropLong {
                champ: "mention",
                ..
            }
        )));
    }

    #[test]
    fn sans_note_sans_sanction() {
        let mut b = base(Trame::SansNote);
        for x in &mut b.enseignements {
            x.resultat = Resultat::Positionnement("Acquis".into());
        }
        assert!(!texte(&b, Exemplaire::Famille)
            .to_lowercase()
            .contains("sanction"));
    }

    #[test]
    fn les_cases_decidees_changent_ce_qui_est_imprime() {
        let mut b = base(Trame::College);
        b.enseignements[0].professeur = Some("Mme Roux".into());
        b.enseignements[0].regroupement = Some("Lettres".into());
        b.enseignements[0].evolution = Some(-1.5);
        let sans = texte(&b, Exemplaire::Famille);
        assert!(!sans.contains("Évol.") && !sans.contains("Rang") && !sans.contains("11,2"));
        b.affichage = Affichage { coefficient: true, moyenne_classe: true, min_max: true, evolution: true };
        b.rang = Some((3, 24));
        b.professeur_principal = Some("M. Petit".into());
        b.phrase_pied = Some("À conserver sans limitation de durée.".into());
        let avec = texte(&b, Exemplaire::Famille);
        for attendu in ["Roux", "Lettres", "−1,5", "3 sur 24", "M. Petit", "11,2", "À conserver"] {
            assert!(avec.contains(attendu), "{attendu} absent : {avec}");
        }
    }

    #[test]
    fn la_moyenne_de_l_annee_a_sa_colonne_ou_passe_dans_le_texte() {
        let mut b = base(Trame::College);
        b.enseignements[0].moyenne_annuelle = Some(13.7);
        b.moyenne_generale_annuelle = Some(12.8);
        let t = texte(&b, Exemplaire::Famille);
        for attendu in ["Année", "13,7", "Moyenne de l'année", "12,8"] {
            assert!(t.contains(attendu), "{attendu} absent : {t}");
        }
        // Toutes les cases : plus de colonne, la valeur reste lisible dans le texte de la matière.
        b.affichage = Affichage { coefficient: true, moyenne_classe: true, min_max: true, evolution: true };
        b.rang = Some((3, 24));
        let t = texte(&b, Exemplaire::Famille);
        for attendu in ["Année : 13,7.", "12,8", "3 sur 24"] {
            assert!(t.contains(attendu), "{attendu} absent : {t}");
        }
    }

    #[test]
    fn habillage_de_l_etablissement_en_tete_et_apercu() {
        let mut b = base(Trame::College);
        b.etablissement.habillage = Some(ent_pdf::Habillage::simple("Institut Habillé"));
        let t = texte(&b, Exemplaire::Famille);
        assert!(t.contains("Institut Habillé"), "{t}");
        assert!(texte(&b, Exemplaire::Apercu).contains("non publié"));
    }

    #[test]
    fn codes_de_trame_aller_retour() {
        for t in [
            Trame::College,
            Trame::LyceeGeneralTechno,
            Trame::LyceePro,
            Trame::SansNote,
        ] {
            assert_eq!(Trame::depuis_code(t.code()), Some(t));
        }
        assert_eq!(Trame::depuis_code("autre"), None);
    }
}
