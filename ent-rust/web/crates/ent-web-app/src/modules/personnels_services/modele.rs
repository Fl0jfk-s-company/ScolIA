//! Logique d'écran pure de la répartition des services d'enseignement (socle 6, lot P3, écrans PRS-40 à PRS-49 et
//! PRS-54) : libellés, tons, lecture des heures saisies, corps des requêtes. Aucune règle métier : le serveur décide
//! (droits, cloisonnement, suppléance, unicité, alertes). L'écran n'invente aucune alerte : il affiche celles du serveur.

use chrono::NaiveDate;
use ent_types::personnels_services::{
    AjouterIntervenantBody, CouvertureAgentDto, CreerServiceBody, InterventionDto,
    LigneRemplacementDto, NommerSuppleantBody, RemplacementAgentDto, RepartitionDto, ServiceDto,
    TitulaireInitialBody,
};
use ent_types::referentiel_admin::AnneeStatutDto;
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Heures hebdomadaires plausibles saisies à la main (garde-fou de saisie ; le serveur reste juge).
const HEURES_MAX: f64 = 40.0;

pub const ETATS: [(&str, &str); 5] = [
    ("", "Tous les états"),
    ("ouvert", "Ouverts"),
    ("prevu", "Prévus (année suivante)"),
    ("clos", "Clos"),
    ("annule", "Annulés"),
];

pub const MODALITES: [(&str, &str); 7] = [
    ("cours", "Cours"),
    ("tp", "Travaux pratiques"),
    ("co_intervention", "Co-intervention"),
    ("accompagnement", "Accompagnement"),
    ("option", "Option"),
    ("dispositif", "Dispositif"),
    ("autre", "Autre"),
];

pub const NATURES: [(&str, &str); 5] = [
    ("titulaire", "Titulaire"),
    ("co_enseignant", "Co-enseignant"),
    ("assistant", "Assistant"),
    ("intervenant", "Intervenant"),
    ("stagiaire_observateur", "Stagiaire observateur"),
];

pub const MOTIFS_CORRECTION: [(&str, &str); 3] = [
    ("erreur_saisie", "Erreur de saisie"),
    ("doublon", "Doublon"),
    ("autre", "Autre motif"),
];

pub const ORIGINES_SUPPLEANCE: [(&str, &str); 3] = [
    ("", "Selon la situation du service"),
    ("absence", "Absence du titulaire"),
    ("vacance", "Poste vacant"),
];

fn chercher(
    table: &[(&'static str, &'static str)],
    code: &str,
    defaut: &'static str,
) -> &'static str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or(defaut)
}

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "ouvert" => "Ouvert",
        "prevu" => "Prévu",
        "clos" => "Clos",
        "annule" => "Annulé",
        _ => "État inconnu",
    }
}

pub fn ton_etat(code: &str) -> TonEtat {
    match code {
        "ouvert" => TonEtat::Ok,
        "prevu" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_modalite(code: &str) -> &'static str {
    chercher(&MODALITES, code, "Modalité inconnue")
}

pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "suppleant" => "Suppléant",
        autre => chercher(&NATURES, autre, "Nature inconnue"),
    }
}

pub fn libelle_alerte(code: &str) -> &'static str {
    match code {
        "hors_engagement" => "Agent sans engagement à cette date",
        "heures_depassees" => "Heures attribuées supérieures aux heures dues",
        "doublon_probable" => "Doublon probable d'un autre service",
        "vacant" => "Service vacant",
        _ => "Alerte inconnue",
    }
}

pub fn ton_alerte(code: &str) -> TonEtat {
    match code {
        "vacant" | "hors_engagement" | "heures_depassees" => TonEtat::Avertissement,
        _ => TonEtat::Info,
    }
}

/// Heures affichées à la française : « 18 h », « 2,5 h ».
pub fn heures(h: f64) -> String {
    let texte = if (h - h.round()).abs() < 0.005 {
        format!("{}", h.round() as i64)
    } else {
        format!("{h:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    };
    format!("{texte} h")
}

pub fn heures_option(h: Option<f64>) -> String {
    h.map(heures).unwrap_or_else(|| "non précisées".to_string())
}

/// Année d'un service à créer : celle choisie, sinon l'année marquée courante (le serveur l'exige hors cours).
pub fn annee_de_creation(choisie: &str, annees: &[AnneeStatutDto]) -> Option<Uuid> {
    Uuid::parse_str(choisie)
        .ok()
        .or_else(|| annees.iter().find(|a| a.courante).map(|a| a.id))
}

/// Lit une saisie d'heures : vide = non précisées, virgule ou point acceptés.
pub fn lire_heures(saisie: &str) -> Result<Option<f64>, &'static str> {
    let s = saisie.trim().replace(',', ".");
    if s.is_empty() {
        return Ok(None);
    }
    match s.parse::<f64>() {
        Ok(h) if h.is_finite() && h > 0.0 && h <= HEURES_MAX => Ok(Some(h)),
        Ok(_) => Err("Indiquez un nombre d'heures supérieur à 0 et d'au plus 40."),
        Err(_) => Err("Les heures doivent être un nombre, par exemple 2,5."),
    }
}

/// Date saisie dans un champ natif (`AAAA-MM-JJ`), vide si absente.
pub fn lire_date(saisie: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d").ok()
}

pub fn periode(du: Option<NaiveDate>, au: Option<NaiveDate>) -> String {
    let f = |d: NaiveDate| d.format("%d/%m/%Y").to_string();
    match (du, au) {
        (Some(d), Some(a)) => format!("du {} au {}", f(d), f(a)),
        (Some(d), None) => format!("depuis le {}", f(d)),
        (None, Some(a)) => format!("jusqu'au {}", f(a)),
        (None, None) => "toute l'année".to_string(),
    }
}

/// Classe ou groupe visé par un service, à partir des listes de l'année affichée.
pub fn cible(s: &ServiceDto, classes: &[(Uuid, String)], groupes: &[(Uuid, String)]) -> String {
    let trouve = |liste: &[(Uuid, String)], id: Uuid| {
        liste.iter().find(|(i, _)| *i == id).map(|(_, c)| c.clone())
    };
    if let Some(id) = s.classe_id {
        return trouve(classes, id).unwrap_or_else(|| "Classe".to_string());
    }
    if let Some(id) = s.groupe_id {
        return trouve(groupes, id).unwrap_or_else(|| "Groupe".to_string());
    }
    "Sans classe ni groupe".to_string()
}

pub fn intitule(s: &ServiceDto, classes: &[(Uuid, String)], groupes: &[(Uuid, String)]) -> String {
    format!("{} — {}", cible(s, classes, groupes), s.matiere_libelle)
}

/// Une intervention peut être terminée tant qu'elle est active et non annulée.
pub fn peut_terminer(i: &InterventionDto) -> bool {
    i.active && !i.annulee
}

/// Une erreur de saisie se corrige (annulation motivée) tant que l'intervention n'est pas annulée.
pub fn peut_corriger(i: &InterventionDto) -> bool {
    !i.annulee
}

/// Un service clos ou annulé n'accepte plus d'intervenant ni de suppléant.
pub fn accepte_intervenants(s: &ServiceDto) -> bool {
    matches!(s.etat.as_str(), "ouvert" | "prevu")
}

pub fn peut_clore(s: &ServiceDto) -> bool {
    s.etat == "ouvert"
}

pub fn peut_ouvrir(s: &ServiceDto) -> bool {
    s.etat == "prevu"
}

/// L'annulation d'un service est refusée par le serveur s'il porte une saisie ; l'écran la propose pour un service
/// ouvert ou prévu et traduit le refus.
pub fn peut_annuler(s: &ServiceDto) -> bool {
    matches!(s.etat.as_str(), "ouvert" | "prevu")
}

/// Résumé lu par un lecteur d'écran : nature, nom, période, heures et saisie effective.
pub fn phrase_intervention(i: &InterventionDto) -> String {
    let mut p = format!(
        "{} : {}, {}",
        libelle_nature(&i.nature),
        i.agent,
        periode(Some(i.du), i.au)
    );
    if let Some(h) = i.heures_hebdo {
        p.push_str(&format!(", {} par semaine", heures(h)));
    }
    if i.annulee {
        p.push_str(", annulée");
    } else if i.saisie_effective {
        p.push_str(", saisit actuellement");
    } else if i.saisie && i.active {
        p.push_str(", ne saisit pas (suppléance en cours)");
    }
    p
}

pub fn phrase_couverture(a: &CouvertureAgentDto) -> String {
    match a.heures_dues {
        Some(d) => format!(
            "{} attribuées sur {} dues",
            heures(a.heures_attribuees),
            heures(d)
        ),
        None => format!(
            "{} attribuées, heures dues non renseignées",
            heures(a.heures_attribuees)
        ),
    }
}

pub fn ton_couverture(a: &CouvertureAgentDto) -> TonEtat {
    match a.heures_dues {
        Some(d) if a.heures_attribuees > d => TonEtat::Avertissement,
        Some(d) if (a.heures_attribuees - d).abs() < 0.005 => TonEtat::Ok,
        Some(_) => TonEtat::Info,
        None => TonEtat::Neutre,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tuile {
    pub libelle: &'static str,
    pub valeur: String,
    pub ton: TonEtat,
}

pub fn tuiles(r: &RepartitionDto) -> Vec<Tuile> {
    let alertes: usize = r.services.iter().map(|s| s.alertes.len()).sum();
    let depassements = r
        .agents
        .iter()
        .filter(|a| ton_couverture(a) == TonEtat::Avertissement)
        .count();
    let t = |libelle, n: i64, ton| Tuile {
        libelle,
        valeur: n.to_string(),
        ton: if n > 0 { ton } else { TonEtat::Neutre },
    };
    vec![
        Tuile {
            libelle: "Services",
            valeur: r.services.len().to_string(),
            ton: TonEtat::Neutre,
        },
        t("Services vacants", r.vacants, TonEtat::Avertissement),
        t(
            "Alertes de cohérence",
            alertes as i64,
            TonEtat::Avertissement,
        ),
        t(
            "Agents au-delà de leurs heures dues",
            depassements as i64,
            TonEtat::Avertissement,
        ),
    ]
}

pub fn jour_semaine(j: i16) -> &'static str {
    match j {
        1 => "lundi",
        2 => "mardi",
        3 => "mercredi",
        4 => "jeudi",
        5 => "vendredi",
        6 => "samedi",
        7 => "dimanche",
        _ => "jour inconnu",
    }
}

/// Saisie du formulaire de création d'un service.
#[derive(Clone, Debug, Default)]
pub struct SaisieService {
    pub annee: Option<Uuid>,
    pub cible: String,
    pub matiere: String,
    pub modalite: String,
    pub code: String,
    pub heures: String,
    pub titulaire: String,
    pub du: String,
}

/// La cible est choisie dans une liste unique : `classe:<uuid>` ou `groupe:<uuid>`.
pub fn lire_cible(valeur: &str) -> Option<(bool, Uuid)> {
    let (genre, id) = valeur.split_once(':')?;
    let id = Uuid::parse_str(id).ok()?;
    match genre {
        "classe" => Some((true, id)),
        "groupe" => Some((false, id)),
        _ => None,
    }
}

pub fn construire_creation(s: &SaisieService) -> Result<CreerServiceBody, &'static str> {
    let (est_classe, cible_id) =
        lire_cible(&s.cible).ok_or("Choisissez la classe ou le groupe.")?;
    let matiere = Uuid::parse_str(&s.matiere).map_err(|_| "Choisissez la matière.")?;
    let h = lire_heures(&s.heures)?;
    let code = s.code.trim();
    if code.chars().count() > 40 {
        return Err("Le code est limité à 40 caractères.");
    }
    let titulaire = match Uuid::parse_str(&s.titulaire) {
        Ok(agent_id) => Some(TitulaireInitialBody {
            agent_id,
            du: lire_date(&s.du),
            heures_hebdo: None,
        }),
        Err(_) => None,
    };
    Ok(CreerServiceBody {
        annee_id: s.annee,
        classe_id: est_classe.then_some(cible_id),
        groupe_id: (!est_classe).then_some(cible_id),
        matiere_id: Some(matiere),
        modalite: (!s.modalite.is_empty()).then(|| s.modalite.clone()),
        code: (!code.is_empty()).then(|| code.to_string()),
        heures_hebdo: h,
        du: lire_date(&s.du),
        titulaire,
        ..CreerServiceBody::default()
    })
}

pub fn construire_intervenant(
    agent: &str,
    nature: &str,
    du: &str,
    au: &str,
    h: &str,
) -> Result<AjouterIntervenantBody, &'static str> {
    let agent_id = Uuid::parse_str(agent).map_err(|_| "Choisissez l'agent.")?;
    if !NATURES.iter().any(|(c, _)| *c == nature) {
        return Err("Choisissez la nature de l'intervention.");
    }
    let (du, au) = (lire_date(du), lire_date(au));
    if let (Some(d), Some(a)) = (du, au) {
        if a < d {
            return Err("La fin ne peut pas précéder le début.");
        }
    }
    Ok(AjouterIntervenantBody {
        agent_id,
        nature: nature.to_string(),
        du,
        au,
        heures_hebdo: lire_heures(h)?,
        droits: None,
    })
}

pub fn construire_suppleant(
    agent: &str,
    du: &str,
    au: &str,
    origine: &str,
) -> Result<NommerSuppleantBody, &'static str> {
    let agent_id = Uuid::parse_str(agent).map_err(|_| "Choisissez le suppléant.")?;
    let du = lire_date(du).ok_or("Indiquez le premier jour de la suppléance.")?;
    let au = lire_date(au);
    if let Some(a) = au {
        if a < du {
            return Err("La fin ne peut pas précéder le début.");
        }
    }
    Ok(NommerSuppleantBody {
        agent_id,
        du,
        au,
        origine: (!origine.is_empty()).then(|| origine.to_string()),
        origine_ref: None,
    })
}

pub fn libelle_resultat(code: &str) -> &'static str {
    match code {
        "a_faire" => "Sera repris",
        "fait" => "Repris",
        "deja_intervenant" => "Le successeur intervient déjà : rien n'est écrasé",
        "deja_termine" => "Intervention déjà terminée",
        _ => "Résultat inconnu",
    }
}

pub fn ton_resultat(code: &str) -> TonEtat {
    match code {
        "fait" => TonEtat::Ok,
        "a_faire" => TonEtat::Info,
        _ => TonEtat::Avertissement,
    }
}

pub fn phrase_remplacement(r: &RemplacementAgentDto) -> String {
    let n = |codes: &[&str]| {
        r.lignes
            .iter()
            .filter(|l: &&LigneRemplacementDto| codes.contains(&l.resultat.as_str()))
            .count()
    };
    let (faits, a_faire, ignores) = (
        n(&["fait"]),
        n(&["a_faire"]),
        r.lignes.len() - n(&["fait", "a_faire"]),
    );
    let pluriel = |k: usize| if k > 1 { "s" } else { "" };
    if r.apercu {
        format!(
            "Aperçu : {a_faire} intervention{} à reprendre, {ignores} laissée{} telle{} quelle{}. Rien n'a été écrit.",
            pluriel(a_faire),
            pluriel(ignores),
            pluriel(ignores),
            pluriel(ignores)
        )
    } else {
        format!(
            "{faits} intervention{} reprise{} ; {ignores} laissée{} telle{} quelle{}.",
            pluriel(faits),
            pluriel(faits),
            pluriel(ignores),
            pluriel(ignores),
            pluriel(ignores)
        )
    }
}

/// Le remplacement d'un agent exige deux agents différents et une date.
pub fn remplacement_valide(sortant: &str, entrant: &str, a_partir_du: &str) -> bool {
    !sortant.is_empty()
        && !entrant.is_empty()
        && sortant != entrant
        && lire_date(a_partir_du).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intervention(
        nature: &str,
        active: bool,
        annulee: bool,
        saisie_effective: bool,
    ) -> InterventionDto {
        InterventionDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            agent: "Mme Durand".into(),
            nature: nature.into(),
            du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            au: None,
            heures_hebdo: Some(4.5),
            saisie: nature == "titulaire",
            saisie_effective,
            droits: None,
            origine: "manuel".into(),
            origine_ref: None,
            annulee,
            active,
        }
    }

    fn service(etat: &str) -> ServiceDto {
        ServiceDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            cours_id: None,
            classe_id: None,
            groupe_id: None,
            matiere_id: None,
            matiere_libelle: "Mathématiques".into(),
            modalite: "cours".into(),
            code: None,
            heures_hebdo: Some(4.0),
            heures_annuelles: None,
            du: None,
            au: None,
            etat: etat.into(),
            source: "manuel".into(),
            remplace_service_id: None,
            vacant: false,
            intervenants: vec![],
            alertes: vec![],
        }
    }

    #[test]
    fn les_heures_se_lisent_avec_virgule_ou_point() {
        assert_eq!(lire_heures(""), Ok(None));
        assert_eq!(lire_heures("  "), Ok(None));
        assert_eq!(lire_heures("4"), Ok(Some(4.0)));
        assert_eq!(lire_heures("2,5"), Ok(Some(2.5)));
        assert_eq!(lire_heures("2.5"), Ok(Some(2.5)));
    }

    #[test]
    fn les_heures_absurdes_sont_refusees_avant_l_envoi() {
        for s in ["0", "-3", "61", "abc", "NaN", "inf"] {
            assert!(lire_heures(s).is_err(), "{s}");
        }
    }

    #[test]
    fn les_heures_s_affichent_a_la_francaise() {
        assert_eq!(heures(18.0), "18 h");
        assert_eq!(heures(2.5), "2,5 h");
        assert_eq!(heures(1.25), "1,25 h");
        assert_eq!(heures_option(None), "non précisées");
    }

    #[test]
    fn la_cible_vient_des_listes_de_l_annee() {
        let c = Uuid::from_u128(1);
        let g = Uuid::from_u128(2);
        let classes = vec![(c, "6A".to_string())];
        let groupes = vec![(g, "LATIN".to_string())];
        let mut s = service("ouvert");
        s.classe_id = Some(c);
        assert_eq!(cible(&s, &classes, &groupes), "6A");
        assert_eq!(intitule(&s, &classes, &groupes), "6A — Mathématiques");
        s.classe_id = None;
        s.groupe_id = Some(g);
        assert_eq!(cible(&s, &classes, &groupes), "LATIN");
        s.groupe_id = Some(Uuid::from_u128(9));
        assert_eq!(cible(&s, &classes, &groupes), "Groupe");
        s.groupe_id = None;
        assert_eq!(cible(&s, &classes, &groupes), "Sans classe ni groupe");
    }

    #[test]
    fn les_actions_proposees_suivent_l_etat_du_service() {
        let ouvert = service("ouvert");
        assert!(peut_clore(&ouvert) && peut_annuler(&ouvert) && accepte_intervenants(&ouvert));
        assert!(!peut_ouvrir(&ouvert));
        let prevu = service("prevu");
        assert!(peut_ouvrir(&prevu) && accepte_intervenants(&prevu) && !peut_clore(&prevu));
        for etat in ["clos", "annule"] {
            let s = service(etat);
            assert!(
                !peut_clore(&s)
                    && !peut_ouvrir(&s)
                    && !peut_annuler(&s)
                    && !accepte_intervenants(&s)
            );
        }
    }

    #[test]
    fn une_intervention_annulee_ne_se_termine_ni_ne_se_corrige() {
        assert!(peut_terminer(&intervention("titulaire", true, false, true)));
        assert!(peut_corriger(&intervention(
            "titulaire",
            false,
            false,
            false
        )));
        assert!(!peut_terminer(&intervention(
            "titulaire",
            false,
            false,
            false
        )));
        let annulee = intervention("titulaire", false, true, false);
        assert!(!peut_terminer(&annulee) && !peut_corriger(&annulee));
    }

    #[test]
    fn la_phrase_d_une_intervention_dit_qui_saisit() {
        let saisit = phrase_intervention(&intervention("titulaire", true, false, true));
        assert!(
            saisit.contains("Titulaire : Mme Durand") && saisit.contains("saisit actuellement")
        );
        assert!(saisit.contains("4,5 h par semaine"));
        let remplace = phrase_intervention(&intervention("titulaire", true, false, false));
        assert!(remplace.contains("suppléance en cours"));
        let annulee = phrase_intervention(&intervention("assistant", false, true, false));
        assert!(annulee.contains("annulée") && !annulee.contains("saisit"));
        assert_eq!(libelle_nature("suppleant"), "Suppléant");
    }

    #[test]
    fn la_couverture_compare_attribue_et_du() {
        let a = |att, du| CouvertureAgentDto {
            agent_id: Uuid::nil(),
            agent: "X".into(),
            heures_attribuees: att,
            heures_dues: du,
            services: 3,
        };
        assert_eq!(ton_couverture(&a(20.0, Some(18.0))), TonEtat::Avertissement);
        assert_eq!(ton_couverture(&a(18.0, Some(18.0))), TonEtat::Ok);
        assert_eq!(ton_couverture(&a(12.0, Some(18.0))), TonEtat::Info);
        assert_eq!(ton_couverture(&a(12.0, None)), TonEtat::Neutre);
        assert_eq!(
            phrase_couverture(&a(12.0, Some(18.0))),
            "12 h attribuées sur 18 h dues"
        );
        assert!(phrase_couverture(&a(12.0, None)).contains("non renseignées"));
    }

    #[test]
    fn les_tuiles_comptent_ce_que_dit_le_serveur() {
        let mut s = service("ouvert");
        s.alertes = vec![ent_types::personnels_services::AlerteServiceDto {
            code: "vacant".into(),
            service_id: None,
            agent_id: None,
        }];
        let r = RepartitionDto {
            le: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            services: vec![s, service("ouvert")],
            agents: vec![CouvertureAgentDto {
                agent_id: Uuid::nil(),
                agent: "X".into(),
                heures_attribuees: 20.0,
                heures_dues: Some(18.0),
                services: 4,
            }],
            vacants: 1,
        };
        let t = tuiles(&r);
        assert_eq!(t[0].valeur, "2");
        assert_eq!(t[1].valeur, "1");
        assert_eq!(t[1].ton, TonEtat::Avertissement);
        assert_eq!(t[2].valeur, "1");
        assert_eq!(t[3].valeur, "1");
        let vide = RepartitionDto {
            services: vec![],
            agents: vec![],
            vacants: 0,
            ..r
        };
        assert!(tuiles(&vide).iter().all(|x| x.ton == TonEtat::Neutre));
    }

    #[test]
    fn la_cible_se_lit_dans_la_liste_unique() {
        let id = Uuid::from_u128(7);
        assert_eq!(lire_cible(&format!("classe:{id}")), Some((true, id)));
        assert_eq!(lire_cible(&format!("groupe:{id}")), Some((false, id)));
        for mauvais in ["", "classe", "classe:xx", &format!("autre:{id}")] {
            assert_eq!(lire_cible(mauvais), None, "{mauvais}");
        }
    }

    #[test]
    fn la_creation_exige_cible_et_matiere() {
        let classe = Uuid::from_u128(1);
        let matiere = Uuid::from_u128(2);
        let ok = SaisieService {
            cible: format!("classe:{classe}"),
            matiere: matiere.to_string(),
            heures: "4,5".into(),
            ..SaisieService::default()
        };
        let b = construire_creation(&ok).unwrap();
        assert_eq!(b.classe_id, Some(classe));
        assert_eq!(b.groupe_id, None);
        assert_eq!(b.matiere_id, Some(matiere));
        assert_eq!(b.heures_hebdo, Some(4.5));
        assert!(b.titulaire.is_none() && b.modalite.is_none() && b.code.is_none());

        let groupe = SaisieService {
            cible: format!("groupe:{classe}"),
            ..ok.clone()
        };
        let b = construire_creation(&groupe).unwrap();
        assert_eq!((b.classe_id, b.groupe_id), (None, Some(classe)));

        assert!(construire_creation(&SaisieService {
            cible: String::new(),
            ..ok.clone()
        })
        .is_err());
        assert!(construire_creation(&SaisieService {
            matiere: String::new(),
            ..ok.clone()
        })
        .is_err());
        assert!(construire_creation(&SaisieService {
            heures: "x".into(),
            ..ok.clone()
        })
        .is_err());
        assert!(construire_creation(&SaisieService {
            code: "x".repeat(41),
            ..ok
        })
        .is_err());
    }

    #[test]
    fn la_creation_peut_poser_un_titulaire_a_une_date() {
        let agent = Uuid::from_u128(3);
        let s = SaisieService {
            cible: format!("classe:{}", Uuid::from_u128(1)),
            matiere: Uuid::from_u128(2).to_string(),
            titulaire: agent.to_string(),
            du: "2026-09-01".into(),
            modalite: "tp".into(),
            code: " A ".into(),
            ..SaisieService::default()
        };
        let b = construire_creation(&s).unwrap();
        let t = b.titulaire.unwrap();
        assert_eq!(t.agent_id, agent);
        assert_eq!(t.du, NaiveDate::from_ymd_opt(2026, 9, 1));
        assert_eq!(b.modalite.as_deref(), Some("tp"));
        assert_eq!(b.code.as_deref(), Some("A"));
    }

    #[test]
    fn l_intervenant_exige_agent_nature_et_dates_coherentes() {
        let agent = Uuid::from_u128(4).to_string();
        let b = construire_intervenant(&agent, "co_enseignant", "2026-09-01", "", "2").unwrap();
        assert_eq!(b.nature, "co_enseignant");
        assert_eq!(b.heures_hebdo, Some(2.0));
        assert!(b.au.is_none());
        assert!(construire_intervenant("", "titulaire", "", "", "").is_err());
        assert!(construire_intervenant(&agent, "suppleant", "", "", "").is_err());
        assert!(
            construire_intervenant(&agent, "titulaire", "2026-09-10", "2026-09-01", "").is_err()
        );
        assert!(construire_intervenant(&agent, "titulaire", "", "", "0").is_err());
    }

    #[test]
    fn la_suppleance_exige_un_premier_jour() {
        let agent = Uuid::from_u128(5).to_string();
        let b = construire_suppleant(&agent, "2026-11-02", "", "absence").unwrap();
        assert_eq!(b.origine.as_deref(), Some("absence"));
        assert!(b.au.is_none());
        let libre = construire_suppleant(&agent, "2026-11-02", "2026-11-13", "").unwrap();
        assert!(libre.origine.is_none());
        assert!(construire_suppleant(&agent, "", "", "").is_err());
        assert!(construire_suppleant("", "2026-11-02", "", "").is_err());
        assert!(construire_suppleant(&agent, "2026-11-02", "2026-11-01", "").is_err());
    }

    #[test]
    fn le_remplacement_d_agent_se_decrit_avant_et_apres() {
        let ligne = |r: &str| LigneRemplacementDto {
            service_id: Uuid::nil(),
            intervention_id: Uuid::nil(),
            nature: "titulaire".into(),
            resultat: r.into(),
        };
        let apercu = RemplacementAgentDto {
            apercu: true,
            lignes: vec![
                ligne("a_faire"),
                ligne("a_faire"),
                ligne("deja_intervenant"),
            ],
        };
        let p = phrase_remplacement(&apercu);
        assert!(p.contains("2 interventions à reprendre") && p.contains("Rien n'a été écrit"));
        let fait = RemplacementAgentDto {
            apercu: false,
            lignes: vec![ligne("fait"), ligne("deja_termine")],
        };
        let p = phrase_remplacement(&fait);
        assert!(p.starts_with("1 intervention reprise ; 1 laissée telle quelle"));
        assert_eq!(ton_resultat("deja_intervenant"), TonEtat::Avertissement);
        assert_eq!(libelle_resultat("inconnu"), "Résultat inconnu");
    }

    #[test]
    fn le_remplacement_exige_deux_agents_differents_et_une_date() {
        assert!(remplacement_valide("a", "b", "2026-11-02"));
        assert!(!remplacement_valide("a", "a", "2026-11-02"));
        assert!(!remplacement_valide("", "b", "2026-11-02"));
        assert!(!remplacement_valide("a", "b", ""));
    }

    #[test]
    fn les_libelles_inconnus_ne_sont_jamais_un_code_brut() {
        assert_eq!(libelle_etat("zzz"), "État inconnu");
        assert_eq!(libelle_modalite("zzz"), "Modalité inconnue");
        assert_eq!(libelle_nature("zzz"), "Nature inconnue");
        assert_eq!(libelle_alerte("zzz"), "Alerte inconnue");
        assert_eq!(libelle_alerte("vacant"), "Service vacant");
        assert_eq!(jour_semaine(9), "jour inconnu");
    }

    #[test]
    fn la_periode_se_dit_en_francais() {
        let d = NaiveDate::from_ymd_opt(2026, 9, 1);
        let a = NaiveDate::from_ymd_opt(2027, 6, 30);
        assert_eq!(periode(d, a), "du 01/09/2026 au 30/06/2027");
        assert_eq!(periode(d, None), "depuis le 01/09/2026");
        assert_eq!(periode(None, a), "jusqu'au 30/06/2027");
        assert_eq!(periode(None, None), "toute l'année");
    }

    #[test]
    fn la_creation_porte_l_annee_courante_par_defaut() {
        let annee = |n: u128, courante: bool| AnneeStatutDto {
            reouverte_jusqu_au: None,
            id: Uuid::from_u128(n),
            libelle: "2026-2027".into(),
            date_debut: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            date_fin: NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
            courante,
            statut: "ouverte".into(),
        };
        let l = [annee(1, false), annee(2, true)];
        assert_eq!(annee_de_creation("", &l), Some(Uuid::from_u128(2)));
        let autre = Uuid::from_u128(1).to_string();
        assert_eq!(annee_de_creation(&autre, &l), Some(Uuid::from_u128(1)));
        assert_eq!(annee_de_creation("", &[]), None);
    }

    #[test]
    fn les_heures_au_dela_de_quarante_sont_refusees_comme_au_serveur() {
        assert_eq!(lire_heures("40"), Ok(Some(40.0)));
        assert!(lire_heures("40,5").is_err());
    }
}
