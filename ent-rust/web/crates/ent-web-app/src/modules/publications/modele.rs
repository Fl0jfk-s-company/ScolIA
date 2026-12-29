//! Logique d'écran des publications (pure, sans Leptos ni réseau).
//!
//! Règle d'interface : **aucune publication sans confirmation humaine de l'aperçu**. L'aperçu est calculé par le
//! serveur (droit et portée de l'auteur, liens des responsables) ; la confirmation renvoie son empreinte, que le
//! serveur recalcule. Le bouton de publication n'est proposé que pour un aperçu qui atteint quelqu'un.

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use ent_types::publications::{
    ApercuPublicationDto, ApercuRelanceDto, ConfirmationPublicationBody, CorrectionBody,
    CritereAudienceDto, NouvellePublicationBody, ProgrammationBody, PublicationDto,
    PublicationFilDto, ReglagesSuiviBody, SuiviPublicationDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::temps::{date_heure_paris, date_longue, paris_vers_utc};

pub const TITRE_MAX: usize = 120;
pub const CHAPEAU_MAX: usize = 300;
pub const CORPS_MAX: usize = 8000;
pub const JUSTIFICATION_MAX: usize = 300;
pub const MOTIF_MAX: usize = 300;

/// Saisie du formulaire de publication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaisiePublication {
    pub nature: String,
    pub titre: String,
    pub chapeau: String,
    pub corps: String,
    pub public_vise: String,
    pub importante: bool,
    pub justification: String,
    /// `etablissement`, `classe`, un régime, ou un profil du personnel.
    pub cible: String,
    pub classe_id: String,
}

/// Natures ouvertes dans ce lot (les autres arrivent avec leurs lots).
pub fn natures_ouvertes() -> Vec<(String, String)> {
    [
        "annonce",
        "actualite",
        "lettre",
        "campagne",
        "avis_organisation",
        "note_service",
    ]
    .iter()
    .map(|n| (n.to_string(), libelle_nature(n).to_string()))
    .collect()
}

pub fn publics_ouverts() -> Vec<(String, String)> {
    [
        "responsables",
        "eleves",
        "responsables_et_eleves",
        "personnels",
    ]
    .iter()
    .map(|n| (n.to_string(), libelle_public(n).to_string()))
    .collect()
}

/// Contrôle de forme du texte (le serveur reste juge) : titre, chapeau et texte sans balisage.
pub fn verifier_texte(
    titre: &str,
    chapeau: &str,
    corps: &str,
) -> Result<(String, Option<String>, String), String> {
    let titre = titre.trim();
    let chapeau = chapeau.trim();
    let corps = corps.trim();
    if titre.is_empty() || titre.chars().count() > TITRE_MAX {
        return Err(format!(
            "Le titre est obligatoire ({TITRE_MAX} caractères au plus)."
        ));
    }
    if chapeau.chars().count() > CHAPEAU_MAX {
        return Err(format!(
            "Le chapeau tient en {CHAPEAU_MAX} caractères au plus."
        ));
    }
    if corps.is_empty() || corps.chars().count() > CORPS_MAX {
        return Err(format!(
            "Le texte est obligatoire ({CORPS_MAX} caractères au plus)."
        ));
    }
    if titre.contains('<') || chapeau.contains('<') || corps.contains("</") {
        return Err("Le texte ne peut pas contenir de balisage HTML.".into());
    }
    Ok((
        titre.to_string(),
        (!chapeau.is_empty()).then(|| chapeau.to_string()),
        corps.to_string(),
    ))
}

/// Destinataires proposés selon le public : jamais de classe pour les personnels, jamais de profil pour les familles.
pub fn cibles_pour(public: &str) -> Vec<(String, String)> {
    let l: &[(&str, &str)] = if public == "personnels" {
        &[
            ("etablissement", "Tout le personnel"),
            ("enseignants", "Les enseignants"),
            ("vie_scolaire", "Les CPE"),
            ("administratifs", "Administratif, comptabilité et accueil"),
            ("direction", "La direction"),
            ("sante", "Infirmerie et psychologue"),
            (
                "autres_personnels",
                "Les autres personnels (surveillants, agents…)",
            ),
        ]
    } else {
        &[
            ("classe", "Une classe"),
            ("etablissement", "Tout l'établissement"),
            ("demi_pensionnaires", "Les demi-pensionnaires"),
            ("internes", "Les internes"),
            ("externes", "Les externes"),
        ]
    };
    l.iter()
        .map(|(v, t)| (v.to_string(), t.to_string()))
        .collect()
}

pub fn composer(s: &SaisiePublication) -> Result<NouvellePublicationBody, String> {
    let (titre, chapeau, corps) = verifier_texte(&s.titre, &s.chapeau, &s.corps)?;
    let justification = s.justification.trim();
    if s.importante
        && (justification.is_empty() || justification.chars().count() > JUSTIFICATION_MAX)
    {
        return Err(
            "Une publication importante se justifie en une phrase (300 caractères au plus).".into(),
        );
    }
    if s.nature == "note_service" && s.public_vise != "personnels" {
        return Err("Une note de service s'adresse aux personnels.".into());
    }
    // Mission ou équipe (personnels seulement) : « mission:<id> » ou « equipe:<id> ».
    let cible_personnels = (s.public_vise == "personnels")
        .then(|| s.cible.split_once(':'))
        .flatten()
        .filter(|(t, _)| matches!(*t, "mission" | "equipe"));
    if cible_personnels.is_none()
        && !cibles_pour(&s.public_vise)
            .iter()
            .any(|(v, _)| v == &s.cible)
    {
        return Err("Choisissez les destinataires.".into());
    }
    let critere = match s.cible.as_str() {
        _ if cible_personnels.is_some() => {
            let (t, id) = cible_personnels.unwrap_or_default();
            CritereAudienceDto {
                sens: "inclure".into(),
                type_: t.into(),
                cible_id: Some(
                    Uuid::parse_str(id).map_err(|_| "Destinataires inconnus.".to_string())?,
                ),
            }
        }
        "etablissement" => CritereAudienceDto {
            sens: "inclure".into(),
            type_: "etablissement".into(),
            cible_id: None,
        },
        "classe" => CritereAudienceDto {
            sens: "inclure".into(),
            type_: "classe".into(),
            cible_id: Some(
                Uuid::parse_str(s.classe_id.trim())
                    .map_err(|_| "Choisissez une classe.".to_string())?,
            ),
        },
        regime @ ("demi_pensionnaires" | "internes" | "externes" | "enseignants"
        | "vie_scolaire" | "administratifs" | "direction" | "sante"
        | "autres_personnels") => CritereAudienceDto {
            sens: "inclure".into(),
            type_: regime.into(),
            cible_id: None,
        },
        _ => return Err("Destinataires inconnus.".into()),
    };
    Ok(NouvellePublicationBody {
        nature: s.nature.clone(),
        rubrique: None,
        titre,
        chapeau,
        corps,
        public_vise: s.public_vise.clone(),
        importance: if s.importante {
            "importante".into()
        } else {
            "normale".into()
        },
        justification_importance: s.importante.then(|| justification.to_string()),
        criteres: vec![critere],
    })
}

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "annonce" => "Annonce",
        "actualite" => "Actualité",
        "lettre" => "Lettre aux familles",
        "campagne" => "Campagne d'information",
        "avis_organisation" => "Avis d'organisation",
        "note_service" => "Note de service",
        "representants" => "Information des représentants",
        "partenaire" => "Information d'un partenaire",
        _ => "Publication",
    }
}

pub fn libelle_public(p: &str) -> &'static str {
    match p {
        "responsables" => "Responsables légaux",
        "eleves" => "Élèves",
        "responsables_et_eleves" => "Responsables et élèves",
        "personnels" => "Personnels",
        _ => "Public",
    }
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "brouillon" => "Brouillon",
        "soumise" => "En attente de validation",
        "validee" => "Validée",
        "renvoyee" => "Renvoyée",
        "programmee" => "Programmée",
        "publiee" => "Publiée",
        "expiree" => "Expirée",
        "retiree" => "Retirée",
        "archivee" => "Archivée",
        _ => "Inconnu",
    }
}

pub fn ton_statut(s: &str) -> TonEtat {
    match s {
        "publiee" => TonEtat::Ok,
        "brouillon" | "programmee" | "validee" => TonEtat::Info,
        "retiree" | "archivee" | "expiree" => TonEtat::Neutre,
        _ => TonEtat::Avertissement,
    }
}

/// Un aperçu se confirme s'il atteint au moins une personne.
pub fn peut_confirmer(a: &ApercuPublicationDto) -> bool {
    a.nb_destinataires > 0
}

pub fn obstacle(a: &ApercuPublicationDto) -> Option<String> {
    (!peut_confirmer(a))
        .then(|| "Personne ne recevrait cette publication : revoyez les destinataires.".to_string())
}

/// Les chiffres de l'aperçu, en phrases.
pub fn lignes_apercu(a: &ApercuPublicationDto) -> Vec<String> {
    let mut l = Vec::new();
    // Aux personnels, aucun élève n'est concerné : ne pas l'annoncer.
    if a.nb_eleves > 0 || a.nb_destinataires == 0 {
        l.push(format!("{} élève(s) concerné(s)", a.nb_eleves));
    }
    l.push(format!("{} personne(s) informée(s)", a.nb_destinataires));
    if a.nb_eleves_sans_destinataire > 0 {
        l.push(format!(
            "{} élève(s) sans destinataire joignable (aucun responsable avec lien actif ou compte)",
            a.nb_eleves_sans_destinataire
        ));
    }
    l
}

pub fn message_confirmation(a: &ApercuPublicationDto) -> String {
    format!(
        "{} personne(s) vont être informées. Le texte reste dans l'ENT : e-mail et notification ne contiennent aucun contenu.",
        a.nb_destinataires
    )
}

pub fn corps_publication(a: &ApercuPublicationDto) -> ConfirmationPublicationBody {
    ConfirmationPublicationBody {
        empreinte: a.empreinte.clone(),
        nb_destinataires: a.nb_destinataires,
    }
}

/// Motif de retrait valide : non vide, 300 caractères au plus.
pub fn motif_valide(m: &str) -> Result<String, String> {
    let m = m.trim();
    if m.is_empty() || m.chars().count() > MOTIF_MAX {
        return Err("Le motif du retrait est obligatoire (300 caractères au plus).".into());
    }
    Ok(m.to_string())
}

/// Tout ce qui n'est pas déjà retiré, expiré ou archivé se retire (le serveur borne : un auteur limité ne retire
/// que les siennes). Un brouillon s'« abandonne » : même route, motif imposé par l'écran.
pub fn retirable(statut: &str) -> bool {
    matches!(
        statut,
        "brouillon" | "soumise" | "validee" | "renvoyee" | "programmee" | "publiee"
    )
}

pub fn a_publier(statut: &str) -> bool {
    matches!(statut, "brouillon" | "validee")
}

/// Texte et audience modifiables avant toute validation ou diffusion.
pub fn modifiable(statut: &str) -> bool {
    matches!(statut, "brouillon" | "renvoyee")
}

/// Ce que l'auteur peut proposer selon l'état. Le serveur revérifie chaque action (droit, portée, état).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionAuteur {
    Modifier,
    Apercu,
    Soumettre,
    Programmer,
    AnnulerProgrammation,
    Epingler,
    Afficher,
    Corriger,
    Historique,
    Retirer,
}

/// Actions proposées pour une publication. `mienne` : la personne connectée en est l'auteur ; sinon (publieur de
/// niveau établissement) seuls l'historique et le retrait sont proposés.
pub fn actions_auteur(p: &PublicationDto, mienne: bool) -> Vec<ActionAuteur> {
    use ActionAuteur::*;
    let st = p.statut.as_str();
    let mut v = Vec::new();
    if mienne {
        match st {
            "brouillon" => v.extend([Modifier, Apercu, Soumettre, Programmer]),
            "renvoyee" => v.extend([Modifier, Soumettre]),
            "validee" => v.extend([Apercu, Programmer]),
            "programmee" => {
                v.push(AnnulerProgrammation);
                if p.reconfirmation_requise {
                    v.extend([Apercu, Programmer]);
                }
            }
            "publiee" => {
                v.extend([Epingler, Afficher]);
                // Une publication validée ne se corrige pas seule : elle se retire et se republie.
                if !p.validee {
                    v.push(Corriger);
                }
            }
            _ => {}
        }
    }
    if !matches!(st, "brouillon") {
        v.push(Historique);
    }
    if retirable(st) {
        v.push(Retirer);
    }
    v
}

pub fn libelle_action(a: ActionAuteur) -> &'static str {
    match a {
        ActionAuteur::Modifier => "Modifier",
        ActionAuteur::Apercu => "Voir les destinataires",
        ActionAuteur::Soumettre => "Soumettre à validation",
        ActionAuteur::Programmer => "Programmer",
        ActionAuteur::AnnulerProgrammation => "Annuler la programmation",
        ActionAuteur::Epingler => "Épingler",
        ActionAuteur::Afficher => "Période d'affichage",
        ActionAuteur::Corriger => "Corriger",
        ActionAuteur::Historique => "Historique",
        ActionAuteur::Retirer => "Retirer",
    }
}

/// Une publication programmée dont l'audience a varié attend sa reconfirmation : rien ne part avant.
pub fn avertissement_etat(p: &PublicationDto) -> Option<String> {
    match p.statut.as_str() {
        "renvoyee" => Some(match p.renvoi_commentaire.as_deref() {
            Some(c) if !c.trim().is_empty() => format!("Renvoyée par le second regard : « {c} »"),
            _ => "Renvoyée par le second regard.".to_string(),
        }),
        "programmee" if p.reconfirmation_requise => Some(
            "Les destinataires ont changé depuis votre confirmation : rien ne partira avant que vous confirmiez un nouvel aperçu."
                .to_string(),
        ),
        _ => None,
    }
}

/// Ce que dit la ligne d'une publication de son état : envoi programmé, épingle, fin d'affichage.
pub fn lignes_etat(p: &PublicationDto) -> Vec<String> {
    let mut v = Vec::new();
    if p.statut == "programmee" {
        if let Some(q) = p.programmee_le {
            v.push(format!("Envoi programmé : {}", date_heure_paris(q)));
        }
    }
    if p.statut == "publiee" {
        if let Some(j) = p.epinglee_jusqu_au {
            v.push(format!("Épinglée jusqu'au {}", date_longue(j)));
        }
        if let Some(j) = p.affichage_jusqu_au {
            v.push(format!("Affichée jusqu'au {}", date_longue(j)));
        }
    }
    v
}

// ───────────── Programmation, épingle, affichage (bornes miroir du serveur ; le serveur juge) ─────────────

pub const PROGRAMMATION_MIN_MINUTES: i64 = 5;
pub const PROGRAMMATION_MAX_JOURS: i64 = 366;
pub const EPINGLE_JOURS_MAX: i64 = 30;
pub const AFFICHAGE_JOURS_MAX: i64 = 731;

/// Jour et heure saisis (heure de Paris) → programmation de l'aperçu confirmé.
pub fn programmation(
    jour: &str,
    heure: &str,
    apercu: &ApercuPublicationDto,
    maintenant: DateTime<Utc>,
) -> Result<ProgrammationBody, String> {
    if !peut_confirmer(apercu) {
        return Err("Personne ne recevrait cette publication : revoyez les destinataires.".into());
    }
    let jour = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Choisissez le jour de l'envoi.".to_string())?;
    let heure = NaiveTime::parse_from_str(heure.trim(), "%H:%M")
        .map_err(|_| "Choisissez l'heure de l'envoi.".to_string())?;
    let quand = paris_vers_utc(jour.and_time(heure));
    if quand < maintenant + Duration::minutes(PROGRAMMATION_MIN_MINUTES) {
        return Err(format!(
            "L'envoi se programme dans plus de {PROGRAMMATION_MIN_MINUTES} minutes (le temps de pouvoir annuler)."
        ));
    }
    if quand > maintenant + Duration::days(PROGRAMMATION_MAX_JOURS) {
        return Err("L'envoi ne se programme pas plus d'un an à l'avance.".into());
    }
    Ok(ProgrammationBody {
        quand,
        empreinte: apercu.empreinte.clone(),
        nb_destinataires: apercu.nb_destinataires,
    })
}

fn jour_borne(
    saisie: &str,
    aujourdhui: NaiveDate,
    max_jours: i64,
    message_max: &str,
) -> Result<Option<NaiveDate>, String> {
    let saisie = saisie.trim();
    if saisie.is_empty() {
        return Ok(None);
    }
    let jour =
        NaiveDate::parse_from_str(saisie, "%Y-%m-%d").map_err(|_| "Date invalide.".to_string())?;
    if jour < aujourdhui {
        return Err("Cette date est passée.".into());
    }
    if jour > aujourdhui + Duration::days(max_jours) {
        return Err(message_max.to_string());
    }
    Ok(Some(jour))
}

/// Fin d'épingle : vide = désépingler ; au plus 30 jours.
pub fn fin_epingle(saisie: &str, aujourdhui: NaiveDate) -> Result<Option<NaiveDate>, String> {
    jour_borne(
        saisie,
        aujourdhui,
        EPINGLE_JOURS_MAX,
        "Une épingle dure 30 jours au plus.",
    )
}

/// Fin d'affichage : vide = sans fin ; au plus deux ans. Passé l'échéance, la publication sort du fil et reste dans
/// l'historique de chacun.
pub fn fin_affichage(saisie: &str, aujourdhui: NaiveDate) -> Result<Option<NaiveDate>, String> {
    jour_borne(
        saisie,
        aujourdhui,
        AFFICHAGE_JOURS_MAX,
        "L'affichage ne dépasse pas deux ans.",
    )
}

// ───────────── Second regard, corrections, historique ─────────────

/// Commentaire de renvoi : obligatoire (le serveur le garde au journal et le montre à l'auteur).
pub fn commentaire_renvoi(c: &str) -> Result<String, String> {
    let c = c.trim();
    if c.is_empty() || c.chars().count() > MOTIF_MAX {
        return Err("Dites à l'auteur ce qu'il doit corriger (300 caractères au plus).".into());
    }
    Ok(c.to_string())
}

/// Correction après publication. `forme` : rien n'est renvoyé, la lecture reste ; `fond` : les lecteurs sont
/// prévenus par un avis neutre et la lecture est à refaire.
pub fn correction(
    original: &PublicationDto,
    titre: &str,
    chapeau: &str,
    corps: &str,
    type_correction: &str,
    motif: &str,
) -> Result<CorrectionBody, String> {
    let (titre, chapeau, corps) = verifier_texte(titre, chapeau, corps)?;
    if !matches!(type_correction, "forme" | "fond") {
        return Err("Dites s'il s'agit d'une correction de forme ou de fond.".into());
    }
    let motif = motif.trim();
    if motif.is_empty() || motif.chars().count() > MOTIF_MAX {
        return Err("Le motif de la correction est obligatoire (300 caractères au plus).".into());
    }
    if titre == original.titre && chapeau == original.chapeau && corps == original.corps {
        return Err("La correction ne change rien au texte.".into());
    }
    Ok(CorrectionBody {
        titre,
        chapeau,
        corps,
        type_correction: type_correction.to_string(),
        motif: motif.to_string(),
    })
}

pub fn types_correction() -> Vec<(String, String)> {
    vec![
        (
            "forme".to_string(),
            "Forme (faute, mise en page) : personne n'est prévenu".to_string(),
        ),
        (
            "fond".to_string(),
            "Fond (le sens change) : les lecteurs sont prévenus et relisent".to_string(),
        ),
    ]
}

pub fn libelle_type_correction(t: &str) -> &'static str {
    match t {
        "forme" => "correction de forme",
        "fond" => "correction de fond",
        _ => "correction",
    }
}

/// Journal des actes, en mots d'usage.
pub fn libelle_acte(a: &str) -> &'static str {
    match a {
        "creee" => "Brouillon créé",
        "apercu" => "Aperçu des destinataires consulté",
        "modifiee" => "Modifiée",
        "soumise" => "Soumise à validation",
        "validee" => "Validée",
        "renvoyee" => "Renvoyée à l'auteur",
        "programmee" => "Programmée",
        "programmation_annulee" => "Programmation annulée",
        "reconfirmation_requise" => "Reconfirmation demandée (destinataires changés)",
        "publiee" => "Publiée",
        "expiree" => "Expirée",
        "epinglee" => "Épinglée",
        "desepinglee" => "Désépinglée",
        "affichage_regle" => "Période d'affichage réglée",
        "corrigee" => "Corrigée",
        "retiree" => "Retirée",
        "modifiee_par_valideur" => "Modifiée par le valideur, accord demandé",
        "accord_auteur" => "Accord de l'auteur",
        "avis_retrait" => "Avis de retrait envoyé",
        "suivi_regle" => "Suivi de lecture réglé",
        "relancee" => "Relance envoyée",
        "preuve_exportee" => "Preuve de diffusion téléchargée",
        _ => "Acte",
    }
}

/// Étiquettes d'une ligne du fil (l'important d'abord est l'ordre du serveur).
pub fn etiquettes_fil(
    importante: bool,
    epinglee: bool,
    version: i32,
) -> Vec<(&'static str, TonEtat)> {
    let mut v = Vec::new();
    if importante {
        v.push(("Important", TonEtat::Avertissement));
    }
    if epinglee {
        v.push(("Épinglée", TonEtat::Info));
    }
    if version > 1 {
        v.push(("Corrigée", TonEtat::Neutre));
    }
    v
}

// ───────────── Suivi de lecture, prise de connaissance, relances (AN3) ─────────────

pub const ECHEANCE_PRISE_JOURS_MAX: i64 = 366;
/// Seuil miroir du serveur : au moins trois informations dues non lues sur trente jours.
pub const SEUIL_FAMILLE_NON_TOUCHEE: i64 = 3;

/// Saisie du suivi demandé par l'auteur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaisieSuivi {
    pub prise_connaissance: bool,
    pub echeance: String,
    pub information_due: bool,
}

/// Réglage du suivi : l'échéance n'a de sens que si la prise de connaissance est demandée ; entre aujourd'hui et un
/// an (le serveur revérifie).
pub fn reglages_suivi(s: &SaisieSuivi, aujourdhui: NaiveDate) -> Result<ReglagesSuiviBody, String> {
    if !s.prise_connaissance && !s.echeance.trim().is_empty() {
        return Err(
            "Une échéance n'a de sens que si la prise de connaissance est demandée.".into(),
        );
    }
    let echeance = jour_borne(
        &s.echeance,
        aujourdhui,
        ECHEANCE_PRISE_JOURS_MAX,
        "L'échéance ne dépasse pas un an.",
    )?;
    Ok(ReglagesSuiviBody {
        prise_connaissance_requise: s.prise_connaissance,
        prise_connaissance_echeance: echeance,
        information_due: s.information_due,
    })
}

/// Le suivi se lit sur ce qui est parti : publiée, expirée ou retirée (le suivi d'un retrait reste consultable).
pub fn peut_suivre(statut: &str) -> bool {
    matches!(statut, "publiee" | "expiree" | "retiree")
}

/// Résumé du suivi en phrases courtes. Aucun nom de parent : seuls les élèves sont comptés (R-PB61).
pub fn lignes_suivi(s: &SuiviPublicationDto) -> Vec<String> {
    let mut v = Vec::new();
    if s.mode == "personnels" {
        v.push(format!(
            "{} personne(s) destinataire(s), {} ont lu.",
            s.nb_comptes, s.nb_comptes_lus
        ));
    } else {
        v.push(format!(
            "{} élève(s) : {} touché(s) dont {} pleinement, {} non touché(s).",
            s.nb_eleves, s.touches, s.pleinement, s.non_touches
        ));
    }
    if s.prise_requise {
        let echeance = s
            .prise_echeance
            .map(|j| format!(" avant le {}", date_longue(j)))
            .unwrap_or_default();
        v.push(format!(
            "Prise de connaissance demandée{echeance} : {} sur {}.",
            s.nb_comptes_prise, s.nb_comptes
        ));
    }
    v.push(format!(
        "Relances : {} sur {}.",
        s.nb_relances, s.relances_max
    ));
    v
}

/// Que dit l'écran de la relance : proposée, ou la raison pour laquelle elle ne l'est pas.
pub fn texte_relance(s: &SuiviPublicationDto) -> Option<String> {
    if s.relance_possible {
        None
    } else {
        s.relance_refus.clone()
    }
}

/// Texte de l'aperçu de relance, pour la confirmation humaine.
pub fn message_relance(a: &ApercuRelanceDto) -> String {
    format!(
        "Relance {} sur {} : un avis neutre ira à {} personne(s) qui n'ont pas lu (pour {} élève(s)). Les autres ne reçoivent rien.",
        a.numero, a.relances_max, a.nb_destinataires, a.nb_eleves
    )
}

/// Ce que la confirmation renvoie au serveur (l'empreinte est recalculée côté serveur).
pub fn corps_relance(a: &ApercuRelanceDto) -> ConfirmationPublicationBody {
    ConfirmationPublicationBody {
        empreinte: a.empreinte.clone(),
        nb_destinataires: a.nb_destinataires,
    }
}

/// Ce qu'une ligne du fil dit de la prise de connaissance : à faire (avec échéance), faite, ou rien.
pub fn etat_prise_fil(p: &PublicationFilDto) -> Option<(String, TonEtat)> {
    if !p.prise_requise {
        return None;
    }
    if p.prise_faite {
        return Some(("Prise de connaissance faite".to_string(), TonEtat::Ok));
    }
    let libelle = match p.prise_echeance {
        Some(j) => format!("Prise de connaissance à faire avant le {}", date_longue(j)),
        None => "Prise de connaissance à faire".to_string(),
    };
    Some((libelle, TonEtat::Avertissement))
}

/// Une famille signalée : « 4 informations non lues » (jamais le détail de ce qui a été lu).
pub fn libelle_famille_non_touchee(nb: i64) -> String {
    if nb >= SEUIL_FAMILLE_NON_TOUCHEE {
        format!("{nb} informations dues non lues en trente jours")
    } else {
        format!("{nb} information(s) due(s) non lue(s)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> SaisiePublication {
        SaisiePublication {
            nature: "annonce".into(),
            titre: "Sortie".into(),
            chapeau: String::new(),
            corps: "Jeudi matin.".into(),
            public_vise: "responsables".into(),
            importante: false,
            justification: String::new(),
            cible: "etablissement".into(),
            classe_id: String::new(),
        }
    }

    #[test]
    fn saisie_valide_et_normalisee() {
        let b = composer(&saisie()).unwrap();
        assert_eq!(b.importance, "normale");
        assert!(b.chapeau.is_none() && b.justification_importance.is_none());
        assert_eq!(b.criteres.len(), 1);
    }

    #[test]
    fn refus_de_forme() {
        let mut s = saisie();
        s.titre = "  ".into();
        assert!(composer(&s).is_err());
        let mut s = saisie();
        s.titre = "é".repeat(121);
        assert!(composer(&s).is_err());
        let mut s = saisie();
        s.corps = "<script>x</script>".into();
        assert!(composer(&s).is_err());
        let mut s = saisie();
        s.importante = true;
        assert!(composer(&s).is_err(), "importante sans justification");
        s.justification = "Changement d'horaire".into();
        assert_eq!(composer(&s).unwrap().importance, "importante");
        let mut s = saisie();
        s.cible = "classe".into();
        assert!(composer(&s).is_err(), "classe non choisie");
        s.classe_id = Uuid::nil().to_string();
        assert!(composer(&s).is_ok());
    }

    #[test]
    fn apercu_vide_non_confirmable() {
        let a = ApercuPublicationDto {
            publication_id: Uuid::nil(),
            nb_eleves: 3,
            nb_destinataires: 0,
            nb_eleves_sans_destinataire: 3,
            empreinte: "e".into(),
        };
        assert!(!peut_confirmer(&a) && obstacle(&a).is_some());
        assert_eq!(lignes_apercu(&a).len(), 3);
        let b = ApercuPublicationDto {
            nb_destinataires: 2,
            nb_eleves_sans_destinataire: 0,
            ..a
        };
        assert!(peut_confirmer(&b) && obstacle(&b).is_none());
        assert_eq!(corps_publication(&b).nb_destinataires, 2);
    }

    #[test]
    fn retrait_exige_un_motif() {
        assert!(motif_valide("  ").is_err());
        assert!(motif_valide(&"x".repeat(301)).is_err());
        assert_eq!(motif_valide(" erreur de date ").unwrap(), "erreur de date");
        assert!(retirable("publiee") && retirable("brouillon") && !retirable("retiree"));
    }

    fn dto(statut: &str) -> PublicationDto {
        PublicationDto {
            id: Uuid::nil(),
            nature: "annonce".into(),
            statut: statut.into(),
            rubrique: None,
            titre: "Sortie".into(),
            chapeau: None,
            corps: "Jeudi matin.".into(),
            public_vise: "responsables".into(),
            importance: "normale".into(),
            justification_importance: None,
            version: 1,
            auteur_user_id: Uuid::nil(),
            criteres: vec![],
            cree_le: Utc::now(),
            publiee_le: None,
            nb_destinataires: 0,
            nb_lues: 0,
            programmee_le: None,
            reconfirmation_requise: false,
            renvoi_commentaire: None,
            epinglee_jusqu_au: None,
            affichage_jusqu_au: None,
            validee: false,
            prise_connaissance_requise: false,
            prise_connaissance_echeance: None,
            information_due: false,
            nb_relances: 0,
        }
    }

    fn apercu(n: usize) -> ApercuPublicationDto {
        ApercuPublicationDto {
            publication_id: Uuid::nil(),
            nb_eleves: n,
            nb_destinataires: n,
            nb_eleves_sans_destinataire: 0,
            empreinte: "emp".into(),
        }
    }

    fn utc(a: i32, m: u32, j: u32, h: u32, mi: u32) -> DateTime<Utc> {
        DateTime::from_naive_utc_and_offset(
            NaiveDate::from_ymd_opt(a, m, j)
                .unwrap()
                .and_hms_opt(h, mi, 0)
                .unwrap(),
            Utc,
        )
    }

    #[test]
    fn actions_selon_l_etat() {
        use ActionAuteur::*;
        assert_eq!(
            actions_auteur(&dto("brouillon"), true),
            vec![Modifier, Apercu, Soumettre, Programmer, Retirer]
        );
        assert_eq!(
            actions_auteur(&dto("renvoyee"), true),
            vec![Modifier, Soumettre, Historique, Retirer]
        );
        assert_eq!(
            actions_auteur(&dto("soumise"), true),
            vec![Historique, Retirer],
            "une soumise ne se modifie pas"
        );
        assert_eq!(
            actions_auteur(&dto("validee"), true),
            vec![Apercu, Programmer, Historique, Retirer]
        );
        assert_eq!(
            actions_auteur(&dto("publiee"), true),
            vec![Epingler, Afficher, Corriger, Historique, Retirer]
        );
        assert!(actions_auteur(&dto("retiree"), true) == vec![Historique]);
        assert!(actions_auteur(&dto("expiree"), true) == vec![Historique]);
    }

    #[test]
    fn publiee_validee_ne_se_corrige_pas_seule() {
        let mut p = dto("publiee");
        p.validee = true;
        let a = actions_auteur(&p, true);
        assert!(!a.contains(&ActionAuteur::Corriger));
        assert!(a.contains(&ActionAuteur::Retirer));
    }

    #[test]
    fn programmee_ne_propose_l_apercu_qu_a_reconfirmer() {
        use ActionAuteur::*;
        let mut p = dto("programmee");
        assert_eq!(
            actions_auteur(&p, true),
            vec![AnnulerProgrammation, Historique, Retirer]
        );
        assert!(avertissement_etat(&p).is_none());
        p.reconfirmation_requise = true;
        assert_eq!(
            actions_auteur(&p, true),
            vec![
                AnnulerProgrammation,
                Apercu,
                Programmer,
                Historique,
                Retirer
            ]
        );
        assert!(avertissement_etat(&p).is_some());
    }

    #[test]
    fn la_publication_d_un_autre_n_offre_que_l_historique_et_le_retrait() {
        use ActionAuteur::*;
        assert_eq!(
            actions_auteur(&dto("publiee"), false),
            vec![Historique, Retirer]
        );
        assert!(actions_auteur(&dto("brouillon"), false) == vec![Retirer]);
    }

    #[test]
    fn le_renvoi_se_dit_a_l_auteur() {
        let mut p = dto("renvoyee");
        assert_eq!(
            avertissement_etat(&p).as_deref(),
            Some("Renvoyée par le second regard.")
        );
        p.renvoi_commentaire = Some("Préciser la date".into());
        assert!(avertissement_etat(&p).unwrap().contains("Préciser la date"));
        assert!(commentaire_renvoi("  ").is_err());
        assert!(commentaire_renvoi(&"x".repeat(301)).is_err());
        assert_eq!(commentaire_renvoi(" ok ").unwrap(), "ok");
    }

    #[test]
    fn programmation_bornee_en_heure_de_paris() {
        let maintenant = utc(2026, 12, 6, 9, 0);
        // 10 h à Paris en hiver = 09 h UTC : trop proche (moins de cinq minutes après `maintenant`).
        assert!(programmation("2026-12-06", "10:02", &apercu(3), maintenant).is_err());
        let p = programmation("2026-12-07", "08:30", &apercu(3), maintenant).unwrap();
        assert_eq!(p.quand, utc(2026, 12, 7, 7, 30), "heure de Paris → UTC");
        assert_eq!((p.empreinte.as_str(), p.nb_destinataires), ("emp", 3));
        // Heure d'été : 08 h 30 à Paris = 06 h 30 UTC.
        let p = programmation("2027-07-01", "08:30", &apercu(3), maintenant).unwrap();
        assert_eq!(p.quand, utc(2027, 7, 1, 6, 30));
        assert!(programmation("2028-01-01", "08:30", &apercu(3), maintenant).is_err());
        assert!(programmation("", "08:30", &apercu(3), maintenant).is_err());
        assert!(programmation("2026-12-07", "", &apercu(3), maintenant).is_err());
        assert!(
            programmation("2026-12-07", "08:30", &apercu(0), maintenant).is_err(),
            "aucun destinataire"
        );
    }

    #[test]
    fn epingle_et_affichage_bornes() {
        let jour = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(fin_epingle("", jour), Ok(None));
        assert_eq!(fin_epingle("2026-12-06", jour).unwrap(), Some(jour));
        assert!(fin_epingle("2026-12-05", jour).is_err());
        assert!(fin_epingle("2027-01-06", jour).is_err(), "31 jours");
        assert!(fin_epingle("2027-01-05", jour).is_ok(), "30 jours");
        assert!(fin_epingle("demain", jour).is_err());
        assert_eq!(fin_affichage("", jour), Ok(None));
        assert!(fin_affichage("2028-12-06", jour).is_ok());
        assert!(fin_affichage("2028-12-08", jour).is_err());
    }

    #[test]
    fn correction_exige_un_changement_un_type_et_un_motif() {
        let p = dto("publiee");
        let ok = |t: &str, c: &str, ty: &str, m: &str| correction(&p, t, "", c, ty, m);
        assert!(
            ok("Sortie", "Jeudi matin.", "forme", "faute").is_err(),
            "rien ne change"
        );
        assert!(
            ok("Sortie", "Vendredi matin.", "", "date").is_err(),
            "type manquant"
        );
        assert!(ok("Sortie", "Vendredi matin.", "autre", "date").is_err());
        assert!(
            ok("Sortie", "Vendredi matin.", "fond", " ").is_err(),
            "motif manquant"
        );
        assert!(
            ok("Sortie", "<b>x</b>", "fond", "date").is_err(),
            "balisage"
        );
        let b = ok("Sortie", "Vendredi matin.", "fond", " date erronée ").unwrap();
        assert_eq!(
            (b.type_correction.as_str(), b.motif.as_str()),
            ("fond", "date erronée")
        );
    }

    #[test]
    fn lignes_d_etat_disent_l_envoi_l_epingle_et_la_fin() {
        let mut p = dto("programmee");
        assert!(lignes_etat(&p).is_empty());
        p.programmee_le = Some(utc(2026, 12, 7, 7, 30));
        assert!(lignes_etat(&p)[0].contains("08:30"), "heure de Paris");
        let mut p = dto("publiee");
        p.epinglee_jusqu_au = NaiveDate::from_ymd_opt(2026, 12, 20);
        p.affichage_jusqu_au = NaiveDate::from_ymd_opt(2027, 1, 5);
        assert_eq!(lignes_etat(&p).len(), 2);
    }

    #[test]
    fn etiquettes_du_fil() {
        assert!(etiquettes_fil(false, false, 1).is_empty());
        let e = etiquettes_fil(true, true, 2);
        assert_eq!(
            e.iter().map(|(l, _)| *l).collect::<Vec<_>>(),
            vec!["Important", "Épinglée", "Corrigée"]
        );
    }

    #[test]
    fn libelles_d_actes_connus() {
        for a in [
            "creee",
            "apercu",
            "modifiee",
            "soumise",
            "validee",
            "renvoyee",
            "programmee",
            "programmation_annulee",
            "reconfirmation_requise",
            "publiee",
            "expiree",
            "epinglee",
            "desepinglee",
            "affichage_regle",
            "corrigee",
            "retiree",
            "suivi_regle",
            "relancee",
            "preuve_exportee",
        ] {
            assert_ne!(libelle_acte(a), "Acte", "{a}");
        }
    }

    fn suivi() -> SuiviPublicationDto {
        SuiviPublicationDto {
            publication_id: Uuid::nil(),
            titre: "Photos".into(),
            statut: "publiee".into(),
            version: 1,
            public_vise: "responsables".into(),
            mode: "familles".into(),
            prise_requise: false,
            prise_echeance: None,
            nb_comptes: 6,
            nb_comptes_lus: 3,
            nb_comptes_prise: 0,
            nb_eleves: 4,
            touches: 3,
            pleinement: 2,
            non_touches: 1,
            nb_relances: 1,
            relances_max: 2,
            relance_possible: true,
            relance_refus: None,
            canal_alternatif_propose: false,
            classes: vec![],
            non_touches_liste: vec![],
            sans_prise: vec![],
            preuve_disponible: false,
        }
    }

    #[test]
    fn le_suivi_se_regle_avec_une_echeance_bornee() {
        let jour = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let ok = |p: bool, e: &str, d: bool| SaisieSuivi {
            prise_connaissance: p,
            echeance: e.into(),
            information_due: d,
        };
        let r = reglages_suivi(&ok(true, "2027-01-10", true), jour).unwrap();
        assert!(r.prise_connaissance_requise && r.information_due);
        assert_eq!(
            r.prise_connaissance_echeance,
            NaiveDate::from_ymd_opt(2027, 1, 10)
        );
        // Sans échéance : permis ; échéance sans prise : refusée ; passée ou trop lointaine : refusée.
        assert!(reglages_suivi(&ok(true, "", false), jour)
            .unwrap()
            .prise_connaissance_echeance
            .is_none());
        assert!(reglages_suivi(&ok(false, "2027-01-10", false), jour).is_err());
        assert!(reglages_suivi(&ok(true, "2026-12-01", false), jour).is_err());
        assert!(reglages_suivi(&ok(true, "2028-12-18", false), jour).is_err());
        assert!(reglages_suivi(&ok(false, "", false), jour)
            .unwrap()
            .prise_connaissance_echeance
            .is_none());
    }

    #[test]
    fn le_suivi_se_dit_sans_nommer_un_parent() {
        let mut s = suivi();
        let l = lignes_suivi(&s);
        assert!(l[0].contains("4 élève(s)") && l[0].contains("3 touché(s) dont 2 pleinement"));
        assert!(l.last().unwrap().contains("1 sur 2"));
        s.prise_requise = true;
        s.nb_comptes_prise = 2;
        assert!(lignes_suivi(&s).iter().any(|x| x.contains("2 sur 6")));
        s.mode = "personnels".into();
        assert!(lignes_suivi(&s)[0].contains("6 personne(s)"));
    }

    #[test]
    fn la_relance_dit_pourquoi_elle_n_est_pas_possible() {
        let mut s = suivi();
        assert!(texte_relance(&s).is_none());
        s.relance_possible = false;
        s.relance_refus = Some("deux relances déjà faites".into());
        assert_eq!(
            texte_relance(&s).as_deref(),
            Some("deux relances déjà faites")
        );
        assert!(peut_suivre("publiee") && peut_suivre("retiree") && !peut_suivre("brouillon"));
        let a = ApercuRelanceDto {
            publication_id: Uuid::nil(),
            numero: 2,
            relances_max: 2,
            nb_destinataires: 5,
            nb_eleves: 4,
            empreinte: "ab".repeat(32),
        };
        assert!(
            message_relance(&a).contains("Relance 2 sur 2")
                && message_relance(&a).contains("5 personne(s)")
        );
        assert_eq!(corps_relance(&a).nb_destinataires, 5);
    }

    #[test]
    fn la_prise_de_connaissance_se_lit_dans_le_fil() {
        let mut p = PublicationFilDto {
            id: Uuid::nil(),
            nature: "annonce".into(),
            importance: "normale".into(),
            version: 1,
            epinglee: false,
            titre: "Règlement".into(),
            chapeau: None,
            corps: "Texte".into(),
            publiee_le: None,
            eleve_id: None,
            lue: false,
            prise_requise: false,
            prise_faite: false,
            prise_echeance: None,
            pendant_absence: false,
        };
        assert!(etat_prise_fil(&p).is_none());
        p.prise_requise = true;
        let (l, t) = etat_prise_fil(&p).unwrap();
        assert!(l.contains("à faire") && t == TonEtat::Avertissement);
        p.prise_echeance = NaiveDate::from_ymd_opt(2027, 1, 10);
        assert!(etat_prise_fil(&p).unwrap().0.contains("avant le"));
        p.prise_faite = true;
        assert_eq!(etat_prise_fil(&p).unwrap().1, TonEtat::Ok);
        assert!(libelle_famille_non_touchee(4).contains("4 informations"));
    }
}
