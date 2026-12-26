//! Logique d'écran de la conformité, sans Leptos ni réseau : libellés, contrôles de saisie et ce qui part au serveur.

use ent_web_api::rgpd_conformite_types::{
    AjusterDureeBody, ChangementRegistreDto, DureeAVenirDto, DureeFicheDto, DureeLueBody,
    FicheBody, PolitiqueConservationDto, QuestionDto, RegistreDto, RegleConservationDto,
    ReponseBody, ValeurReponseDto,
};
use ent_web_ui::TonEtat;

use crate::noyau::temps::date_heure_paris;

pub const BASES: &[(&str, &str)] = &[
    ("mission_interet_public", "Mission d'intérêt public"),
    ("obligation_legale", "Obligation légale"),
    ("contrat", "Contrat"),
    ("consentement", "Consentement"),
    ("interet_legitime", "Intérêt légitime"),
    (
        "sauvegarde_interets_vitaux",
        "Sauvegarde des intérêts vitaux",
    ),
];

pub const RESPONSABLES: &[(&str, &str)] = &[
    ("etablissement", "L'établissement"),
    ("ogec", "L'OGEC"),
    ("autre", "Un autre organisme"),
];

pub const STATUTS: &[(&str, &str)] = &[
    ("prive_sous_contrat", "Privé sous contrat"),
    ("prive_hors_contrat", "Privé hors contrat"),
    ("public", "Public"),
];

pub fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle(liste: &[(&'static str, &'static str)], code: &str) -> &'static str {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Non précisé", |(_, l)| l)
}

/// Texte saisi, sans blancs autour ; `None` s'il est vide.
pub fn non_vide(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|t| !t.is_empty())
}

// ───────────────────────────── Registre ─────────────────────────────

pub fn etat_fiche(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "valide" => ("Validée", TonEtat::Ok),
        "complete" => ("À valider", TonEtat::Info),
        "a_revoir" => ("À revoir", TonEtat::Mal),
        "a_completer" | "non_initialise" => ("Proposée", TonEtat::Avertissement),
        _ => ("État inconnu", TonEtat::Neutre),
    }
}

/// Ce qui a changé depuis la validation, en clair.
pub fn libelle_ecart(nature: &str) -> &'static str {
    match nature {
        "destinataire_ajoute" => "les destinataires ont changé",
        "donnees_changees" => "les données traitées ont changé",
        "soustraitant_change" => "les sous-traitants ont changé",
        "categorie_changee" => "les durées de conservation ont changé",
        "module_active" => "le module a été activé ou éteint",
        _ => "un élément a changé",
    }
}

/// Un motif est demandé seulement quand on s'écarte de la proposition et de la mission d'intérêt public.
pub fn motif_exige(base: &str, proposee: &str) -> bool {
    base != "mission_interet_public" && base != proposee
}

/// Ce que la personne a saisi dans une fiche.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieFiche {
    pub finalite: String,
    pub base_legale: String,
    pub motif: String,
    pub responsable: String,
    pub responsable_libelle: String,
}

pub fn corps_fiche(s: &SaisieFiche, base_proposee: &str) -> Result<FicheBody, &'static str> {
    let finalite = non_vide(&s.finalite).ok_or("Dites à quoi sert ce traitement.")?;
    if finalite.chars().count() > 1000 {
        return Err("La finalité est trop longue (1 000 caractères au plus).");
    }
    // Champ masqué quand aucun motif n'est demandé : une ancienne saisie ne doit pas partir avec la fiche.
    let motif = non_vide(&s.motif).filter(|_| motif_exige(&s.base_legale, base_proposee));
    if motif_exige(&s.base_legale, base_proposee) && motif.is_none() {
        return Err("Expliquez pourquoi vous retenez cette base légale.");
    }
    if motif
        .as_ref()
        .is_some_and(|m| !(3..=500).contains(&m.chars().count()))
    {
        return Err("Le motif doit tenir entre 3 et 500 caractères.");
    }
    let responsable_libelle =
        non_vide(&s.responsable_libelle).filter(|_| s.responsable != "etablissement");
    if s.responsable != "etablissement" && responsable_libelle.is_none() {
        return Err("Donnez le nom du responsable du traitement.");
    }
    Ok(FicheBody {
        finalite: Some(finalite),
        base_legale: s.base_legale.clone(),
        motif,
        responsable: s.responsable.clone(),
        responsable_libelle,
    })
}

/// Où en est le registre, en comptant aussi les traitements hors ScolIA (la validation les exige).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Avancement {
    pub proposees: usize,
    /// Traitements hors ScolIA dont la base légale reste à choisir : ScolIA n'a pas de texte à proposer.
    pub locaux_a_completer: usize,
    pub a_valider: usize,
    pub a_revoir: usize,
    pub validees: usize,
}

pub fn avancement(r: &RegistreDto) -> Avancement {
    let mut a = Avancement::default();
    let etats = r
        .fiches
        .iter()
        .filter(|f| f.actif)
        .map(|f| (f.etat.as_str(), false))
        .chain(
            r.traitements_hors_scolia
                .iter()
                .map(|t| (t.etat.as_str(), true)),
        );
    for (e, local) in etats {
        match e {
            "valide" => a.validees += 1,
            "complete" => a.a_valider += 1,
            "a_revoir" => a.a_revoir += 1,
            _ if local => a.locaux_a_completer += 1,
            _ => a.proposees += 1,
        }
    }
    a
}

impl Avancement {
    pub fn validable(&self) -> bool {
        self.proposees + self.locaux_a_completer + self.a_revoir == 0 && self.a_valider > 0
    }

    /// Ce qu'il reste à faire, en une phrase.
    pub fn phrase(&self) -> String {
        if self.a_revoir > 0 {
            format!(
                "{} fiche(s) à revoir : ouvrez-les, vérifiez ce qui a changé, puis enregistrez-les.",
                self.a_revoir
            )
        } else if self.proposees > 0 {
            format!(
                "{} fiche(s) sont préremplies. Modifiez celles qui le demandent, puis gardez les autres telles quelles.",
                self.proposees
            )
        } else if self.locaux_a_completer > 0 {
            format!(
                "{} traitement(s) hors ScolIA à compléter : ouvrez-les et choisissez leur base légale.",
                self.locaux_a_completer
            )
        } else if self.a_valider > 0 {
            "Toutes les fiches sont complètes : le registre peut être validé.".into()
        } else {
            "Le registre est validé et à jour.".into()
        }
    }
}

// ───────────────────────────── Durées ─────────────────────────────

pub fn duree_en_clair(mois: Option<i32>) -> String {
    match mois {
        None => "non fixée".into(),
        Some(0) => "aucune".into(),
        Some(12) => "1 an".into(),
        Some(n) if n % 12 == 0 => format!("{} ans", n / 12),
        Some(n) => format!("{n} mois"),
    }
}

pub fn sort_en_clair(code: &str) -> &'static str {
    match code {
        "destruction" => "Détruit, après un lot relu par une personne",
        "tri" => "Trié avec le service d'archives",
        "conservation_definitive" => "Conservé définitivement ou versé aux archives",
        "effacement_dossier" => "Effacé selon la règle des sanctions",
        "suit_objet" => "Suit l'objet auquel il se rattache",
        "anonymisation_compte" => "Compte anonymisé après un avis préalable",
        "suit_contrat" => "Suit la fin du contrat",
        _ => "Fixé par une autre règle",
    }
}

pub fn fiabilite_en_clair(code: &str) -> &'static str {
    match code {
        "verifie" => "Durée vérifiée dans le texte cité",
        "recommande" => "Durée recommandée",
        _ => "Durée à vérifier par votre délégué",
    }
}

pub fn etat_regle(r: &RegleConservationDto) -> (&'static str, TonEtat) {
    if r.proposition_en_cours {
        return ("Changement à valider", TonEtat::Info);
    }
    match r.etat.as_str() {
        "validee" => ("Validée", TonEtat::Ok),
        "a_valider" => ("À valider", TonEtat::Info),
        "en_attente_dpo" => ("Attend un délégué", TonEtat::Avertissement),
        _ => ("État inconnu", TonEtat::Neutre),
    }
}

/// Une proposition ouverte existe-t-elle ? Une durée jamais reprise (version 0) ne se valide pas encore.
pub fn validable(r: &RegleConservationDto) -> bool {
    r.proposition_en_cours || (r.version > 0 && r.etat != "validee")
}

/// Ce que la personne valide : la catégorie et la version qu'elle a sous les yeux. Le serveur refuse si elle a changé.
pub fn duree_lue(r: &RegleConservationDto) -> DureeLueBody {
    DureeLueBody {
        code: r.categorie.clone(),
        version: r.proposition.as_ref().map_or(r.version, |p| p.version),
    }
}

pub fn durees_a_valider(p: &PolitiqueConservationDto) -> Vec<DureeLueBody> {
    p.regles
        .iter()
        .filter(|r| validable(r))
        .map(duree_lue)
        .collect()
}

/// « 1 an, puis 10 ans en archive » ; sans archive, la durée seule.
pub fn resume_duree(utilite: Option<i32>, archive: Option<i32>, archivable: bool) -> String {
    if archivable {
        format!(
            "{}, puis {} en archive",
            duree_en_clair(utilite),
            duree_en_clair(archive)
        )
    } else {
        duree_en_clair(utilite)
    }
}

/// Une durée sur une fiche du registre ; celle que le délégué n'a pas validée le dit.
pub fn phrase_duree_fiche(d: &DureeFicheDto) -> String {
    let archive = d.intermediaire_mois.is_some_and(|m| m > 0);
    let reste = if d.etat == "validee" {
        ""
    } else {
        " (pas encore validée)"
    };
    format!(
        "{} : {}{reste}",
        d.libelle,
        resume_duree(d.utilite_mois, d.intermediaire_mois, archive)
    )
}

/// Une archive est-elle possible ? Non quand son maximum est nul (traces d'accès).
pub fn archivable(r: &RegleConservationDto) -> bool {
    r.bornes.intermediaire_max != Some(0)
}

pub fn phrase_a_venir(a: &DureeAVenirDto) -> String {
    let quand = a.le.map_or("bientôt".to_string(), |d| {
        format!("le {}", date_heure_paris(d))
    });
    format!(
        "Durée raccourcie à {} : elle s'appliquera {quand}. D'ici là, rien de plus n'est effacé.",
        duree_en_clair(Some(a.utilite_mois))
    )
}

/// Un changement du registre, en une phrase.
pub fn phrase_changement(c: &ChangementRegistreDto) -> String {
    let clair = |v: &str| match c.champ.as_deref() {
        Some("base_legale") => libelle(BASES, v).to_string(),
        Some("responsable") => libelle(RESPONSABLES, v).to_string(),
        Some("statut") => libelle(STATUTS, v).to_string(),
        _ => v.to_string(),
    };
    let champ = match c.champ.as_deref() {
        Some("finalite") => "à quoi il sert",
        Some("base_legale") => "base légale",
        Some("base_legale_motif") => "explication de la base légale",
        Some("responsable") => "responsable",
        Some("responsable_libelle") => "nom du responsable",
        _ => "",
    };
    let (avant, apres) = (
        c.ancienne.as_deref().map(clair),
        c.nouvelle.as_deref().map(clair),
    );
    let vide = || "rien".to_string();
    match c.evenement.as_str() {
        "proposition_retenue" => format!("{} : texte proposé gardé", c.objet),
        "traitement_ajoute" => format!("Traitement ajouté : {}", c.objet),
        "traitement_retire" => format!("Traitement retiré : {}", c.objet),
        "destinataire_ajoute" => format!(
            "{} : destinataire ajouté, {}",
            c.objet,
            apres.unwrap_or_else(vide)
        ),
        "destinataire_retire" => format!(
            "{} : destinataire retiré, {}",
            c.objet,
            avant.unwrap_or_else(vide)
        ),
        "soustraitant_ajoute" => format!("Sous-traitant ajouté : {}", c.objet),
        "soustraitant_retire" => format!("Sous-traitant retiré : {}", c.objet),
        "statut_modifie" => format!(
            "Statut de l'établissement : « {} » remplacé par « {} »",
            avant.unwrap_or_else(vide),
            apres.unwrap_or_else(vide)
        ),
        _ => format!(
            "{}, {champ} : « {} » remplacé par « {} »",
            c.objet,
            avant.unwrap_or_else(vide),
            apres.unwrap_or_else(vide)
        ),
    }
}

/// Lit une durée en mois ; vide : on ne change rien.
fn lire_mois(saisie: &str, min: Option<u16>, max: Option<u16>) -> Result<Option<u16>, String> {
    let Some(t) = non_vide(saisie) else {
        return Ok(None);
    };
    let n: u16 = t
        .parse()
        .ok()
        .filter(|n| *n <= 1200)
        .ok_or("Une durée s'écrit en mois, de 0 à 1200.")?;
    if let Some(m) = min.filter(|m| n < *m) {
        return Err(format!("La loi demande au moins {m} mois."));
    }
    if let Some(m) = max.filter(|m| n > *m) {
        return Err(format!("La loi autorise au plus {m} mois."));
    }
    Ok(Some(n))
}

pub fn corps_duree(
    r: &RegleConservationDto,
    utilite: &str,
    intermediaire: &str,
    motif: &str,
) -> Result<AjusterDureeBody, String> {
    let utilite_mois = lire_mois(utilite, r.bornes.utilite_min, r.bornes.utilite_max)?;
    let intermediaire_mois = lire_mois(
        intermediaire,
        r.bornes.intermediaire_min,
        r.bornes.intermediaire_max,
    )?;
    if utilite_mois.is_none() && intermediaire_mois.is_none() {
        return Err("Donnez au moins une durée.".into());
    }
    let motif = non_vide(motif)
        .filter(|m| (3..=500).contains(&m.chars().count()))
        .ok_or("Expliquez ce choix en quelques mots (3 à 500 caractères).")?;
    Ok(AjusterDureeBody {
        utilite_mois,
        intermediaire_mois,
        motif,
    })
}

/// Aide d'un champ de durée : les bornes connues, sinon l'unité.
pub fn aide_bornes(min: Option<u16>, max: Option<u16>) -> String {
    match (min, max) {
        (Some(a), Some(b)) => format!("En mois, de {a} à {b} (bornes légales)."),
        (Some(a), None) => format!("En mois, {a} au moins (minimum légal)."),
        (None, Some(b)) => format!("En mois, {b} au plus (maximum légal)."),
        (None, None) => "En mois : 12 pour un an.".into(),
    }
}

// ───────────────────────────── Analyse d'impact ─────────────────────────────

pub const ETAPES: &[(&str, &str)] = &[
    ("profil", "L'établissement"),
    ("traitements_sensibles", "Données et outils sensibles"),
    ("analyse_impact", "Étendue du traitement"),
    ("mesures", "Mesures déjà en place"),
];

/// Valeur d'une réponse, telle qu'elle s'affiche dans son champ.
pub fn valeur_affichee(v: Option<&ValeurReponseDto>) -> String {
    match v {
        Some(ValeurReponseDto::Code(c)) => c.clone(),
        Some(ValeurReponseDto::Texte(t)) => t.clone(),
        Some(ValeurReponseDto::Nombre(n)) => n.to_string(),
        None => String::new(),
    }
}

/// Réponse connue de ScolIA, en clair.
pub fn reponse_connue(q: &QuestionDto) -> String {
    let v = valeur_affichee(q.valeur.as_ref());
    match (q.code.as_str(), v.as_str()) {
        ("profil_etablissement", p) => libelle(STATUTS, p).into(),
        (_, "oui") => "Oui".into(),
        (_, "non") => "Non".into(),
        _ => v,
    }
}

/// Seules les réponses changées partent ; une réponse vidée est effacée.
pub fn reponses_a_envoyer(
    questions: &[QuestionDto],
    saisies: &[(String, String)],
) -> Result<Vec<ReponseBody>, String> {
    let mut v = Vec::new();
    for (code, saisie) in saisies {
        let Some(q) = questions.iter().find(|q| &q.code == code) else {
            continue;
        };
        let saisie = saisie.trim();
        if q.statut == "connu" || saisie == valeur_affichee(q.valeur.as_ref()) {
            continue;
        }
        let valeur = if saisie.is_empty() {
            None
        } else {
            Some(match q.type_question.as_str() {
                "oui_non" => ValeurReponseDto::Code(saisie.into()),
                "nombre" => ValeurReponseDto::Nombre(
                    saisie
                        .parse()
                        .ok()
                        .filter(|n| (0..=1_000_000).contains(n))
                        .ok_or_else(|| format!("« {} » : écrivez un nombre.", q.libelle))?,
                ),
                _ => ValeurReponseDto::Texte(saisie.into()),
            })
        };
        v.push(ReponseBody {
            code: code.clone(),
            valeur,
        });
    }
    Ok(v)
}

// ───────────────────────────── Vue d'ensemble ─────────────────────────────

/// Écran où l'établissement règle un point ouvert ; `None` quand il revient à l'éditeur de ScolIA.
pub fn ecran_du_point(code: &str) -> Option<&'static str> {
    Some(match code {
        "dpo_absent" => "/web/parametres/etablissement",
        "catalogue_non_charge" | "regles_non_validees" => "/web/rgpd/durees",
        "registre_non_initialise"
        | "fiches_a_completer"
        | "fiches_a_revoir"
        | "ecarts_ouverts"
        | "soustraitants_locaux_sans_accord" => "/web/rgpd/registre",
        "aipd_a_revoir" | "aipd_non_validee" | "questionnaire_incomplet" => {
            "/web/rgpd/analyse-impact"
        }
        "mention_non_publiee" | "mention_perimee" => "#rgpd-mentions",
        "documents_manquants" => "#rgpd-documents",
        _ => return None,
    })
}

pub fn libelle_public(code: &str) -> &'static str {
    match code {
        "familles" => "Familles",
        "eleves_college" => "Collégiens",
        "eleves_lycee" => "Lycéens",
        "personnels" => "Personnels",
        "visiteurs" => "Visiteurs du site",
        "candidats" => "Candidats à l'inscription",
        _ => "Autre public",
    }
}

/// États qu'une personne choisit elle-même ; les autres sont posés par ScolIA.
pub const ETATS_DOCUMENT: &[(&str, &str)] = &[
    ("manquant", "À faire"),
    ("valide", "Fait"),
    ("sans_objet", "Sans objet"),
];

/// Ramène un état du serveur à l'un des trois choix de l'écran.
pub fn etat_document(etat: &str) -> &'static str {
    match etat {
        "valide" => "valide",
        "sans_objet" => "sans_objet",
        _ => "manquant",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::rgpd_conformite_types::{
        BornesDto, FicheRegistreDto, PropositionDureeDto, TraitementLocalDto,
    };

    fn saisie(base: &str) -> SaisieFiche {
        SaisieFiche {
            finalite: " Émettre les certificats ".into(),
            base_legale: base.into(),
            responsable: "etablissement".into(),
            ..Default::default()
        }
    }

    #[test]
    fn garder_la_proposition_ne_demande_aucune_justification() {
        let b = corps_fiche(&saisie("contrat"), "contrat").unwrap();
        assert_eq!(b.finalite.as_deref(), Some("Émettre les certificats"));
        assert_eq!((b.motif, b.responsable_libelle), (None, None));
        assert!(corps_fiche(&saisie("mission_interet_public"), "contrat").is_ok());
        assert!(corps_fiche(&saisie("consentement"), "contrat").is_err());
        let mut s = saisie("contrat");
        s.responsable = "ogec".into();
        assert!(corps_fiche(&s, "contrat").is_err());
        s.responsable_libelle = "OGEC Sainte-Marie".into();
        assert!(corps_fiche(&s, "contrat").is_ok());
        // Un nom resté dans le champ ne part pas quand l'établissement est responsable.
        s.responsable = "etablissement".into();
        assert_eq!(
            corps_fiche(&s, "contrat").unwrap().responsable_libelle,
            None
        );
    }

    #[test]
    fn avancement_ignore_les_modules_eteints_et_compte_le_hors_scolia() {
        let f = |etat: &str, actif| FicheRegistreDto {
            etat: etat.into(),
            actif,
            ..Default::default()
        };
        let mut r = RegistreDto {
            fiches: vec![f("complete", true), f("non_initialise", false)],
            ..Default::default()
        };
        assert!(avancement(&r).validable());
        r.traitements_hors_scolia.push(TraitementLocalDto {
            etat: "a_completer".into(),
            ..Default::default()
        });
        let a = avancement(&r);
        assert_eq!(
            (a.proposees, a.locaux_a_completer, a.validable()),
            (0, 1, false),
            "sa base légale se choisit : rien à garder d'un geste"
        );
        assert!(a.phrase().contains("hors ScolIA"));
        r.fiches.push(f("a_revoir", true));
        assert!(avancement(&r).phrase().contains("à revoir"));
    }

    fn regle() -> RegleConservationDto {
        RegleConservationDto {
            categorie: "acc.trace".into(),
            version: 1,
            etat: "a_valider".into(),
            bornes: BornesDto {
                utilite_min: Some(12),
                utilite_max: Some(36),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn une_duree_reste_dans_les_bornes_et_porte_un_motif() {
        let r = regle();
        assert!(corps_duree(&r, "6", "", "essai")
            .unwrap_err()
            .contains("12"));
        assert!(corps_duree(&r, "37", "", "essai")
            .unwrap_err()
            .contains("36"));
        assert!(corps_duree(&r, "", "", "essai").is_err());
        assert!(corps_duree(&r, "deux ans", "", "essai").is_err());
        assert!(corps_duree(&r, "12", "", " ").is_err());
        let b = corps_duree(&r, "12", "", "Choix local").unwrap();
        assert_eq!((b.utilite_mois, b.intermediaire_mois), (Some(12), None));
        assert_eq!(duree_en_clair(Some(24)), "2 ans");
        assert_eq!(duree_en_clair(Some(18)), "18 mois");
    }

    #[test]
    fn seules_les_propositions_ouvertes_se_valident() {
        let mut jamais_reprise = regle();
        jamais_reprise.version = 0;
        let mut validee = regle();
        validee.etat = "validee".into();
        let mut changee = validee.clone();
        changee.categorie = "fin.piece".into();
        changee.proposition_en_cours = true;
        changee.proposition = Some(PropositionDureeDto {
            version: 4,
            ..Default::default()
        });
        let p = PolitiqueConservationDto {
            regles: vec![jamais_reprise, validee, changee, regle()],
            ..Default::default()
        };
        let lues = durees_a_valider(&p);
        assert_eq!(
            lues.iter()
                .map(|d| (d.code.as_str(), d.version))
                .collect::<Vec<_>>(),
            [("fin.piece", 4), ("acc.trace", 1)],
            "la version de la proposition lue, sinon celle de la règle"
        );
    }

    #[test]
    fn une_duree_sans_archive_et_un_changement_se_lisent_en_clair() {
        let mut r = regle();
        assert!(archivable(&r));
        r.bornes.intermediaire_max = Some(0);
        assert_eq!(resume_duree(Some(12), None, archivable(&r)), "1 an");
        let c = ChangementRegistreDto {
            evenement: "fiche_modifiee".into(),
            objet: "Documents".into(),
            champ: Some("base_legale".into()),
            ancienne: Some("mission_interet_public".into()),
            nouvelle: Some("contrat".into()),
            ..Default::default()
        };
        assert_eq!(
            phrase_changement(&c),
            "Documents, base légale : « Mission d'intérêt public » remplacé par « Contrat »"
        );
    }

    #[test]
    fn seules_les_reponses_changees_partent() {
        let q = |code: &str, genre: &str, statut: &str, v: Option<ValeurReponseDto>| QuestionDto {
            code: code.into(),
            type_question: genre.into(),
            statut: statut.into(),
            valeur: v,
            ..Default::default()
        };
        let oui = || Some(ValeurReponseDto::Code("oui".into()));
        let questions = [
            q("sante", "oui_non", "connu", oui()),
            q("biometrie", "oui_non", "repondu", oui()),
            q("outils_ia", "oui_non", "a_repondre", None),
            q("nombre_personnels", "nombre", "a_repondre", None),
        ];
        let s = |c: &str, v: &str| (c.to_string(), v.to_string());
        let envoi = reponses_a_envoyer(
            &questions,
            &[
                s("sante", "non"),
                s("biometrie", "oui"),
                s("outils_ia", "non"),
                s("nombre_personnels", "80"),
            ],
        )
        .unwrap();
        let codes: Vec<&str> = envoi.iter().map(|r| r.code.as_str()).collect();
        assert_eq!(codes, ["outils_ia", "nombre_personnels"]);
        assert!(reponses_a_envoyer(&questions, &[s("nombre_personnels", "beaucoup")]).is_err());
        let efface = reponses_a_envoyer(&questions, &[s("biometrie", "")]).unwrap();
        assert_eq!(efface[0].valeur, None);
    }

    #[test]
    fn un_point_de_l_editeur_ne_renvoie_a_aucun_ecran() {
        assert_eq!(
            ecran_du_point("soustraitants_plateforme_non_renseignes"),
            None
        );
        assert_eq!(
            ecran_du_point("fiches_a_completer"),
            Some("/web/rgpd/registre")
        );
        assert_eq!(etat_document("genere"), "manquant");
    }
}
