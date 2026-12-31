//! Matériel (socle 44, lot M2) : libellés et saisies. **Aucune règle métier** : droits, états admis, unicité du prêt
//! ouvert, doublons de demandes et retards sont ceux du serveur. Aucun nom de personne n'est lu ni affiché.

use ent_types::materiel::EmprunteurDto;
use ent_types::materiel::{
    BienDto, BienSaisieDto, ErreurImportDto, ImportRapportDto, InterventionDto,
    InterventionSaisieDto, MonPretDto, ParcCategorieDto, PretDto, ReservationDto,
    ReservationSaisieDto, SortieBienDto, SortieSaisieDto, SortieTraceDto, TableauDto,
};

pub const CATEGORIES: [(&str, &str); 8] = [
    ("informatique", "Informatique"),
    ("audiovisuel", "Audiovisuel"),
    ("manuel", "Manuel scolaire"),
    ("cle", "Clé"),
    ("sport", "Sport"),
    ("laboratoire", "Laboratoire"),
    ("mobilier", "Mobilier"),
    ("autre", "Autre"),
];

pub const NATURES: [(&str, &str); 3] = [
    ("panne", "Panne"),
    ("besoin", "Besoin"),
    ("securite", "Risque pour la sécurité"),
];
pub const URGENCES: [(&str, &str); 3] = [
    ("basse", "Peu urgent"),
    ("normale", "Normal"),
    ("haute", "Urgent"),
];

fn cherche(t: &[(&str, &'static str)], c: &str) -> &'static str {
    t.iter()
        .find(|(k, _)| *k == c)
        .map(|(_, l)| *l)
        .unwrap_or("—")
}

pub fn libelle_categorie(c: &str) -> &'static str {
    cherche(&CATEGORIES, c)
}

pub fn libelle_nature(c: &str) -> &'static str {
    cherche(&NATURES, c)
}

pub fn libelle_urgence(c: &str) -> &'static str {
    cherche(&URGENCES, c)
}

pub fn libelle_etat_bien(e: &str) -> &'static str {
    match e {
        "en_service" => "En service",
        "en_reparation" => "En réparation",
        "perdu" => "Perdu",
        "reforme" => "Réformé",
        _ => "—",
    }
}

pub const PROPRIETAIRES: [(&str, &str); 4] = [
    ("", "Non renseigné"),
    ("etablissement", "L'établissement"),
    ("collectivite", "La collectivité"),
    ("organisme_gestion", "L'organisme de gestion"),
];
pub const DEVENIRS: [(&str, &str); 6] = [
    ("d3e", "Recyclage des appareils électriques (DEEE)"),
    ("rebut", "Mise au rebut"),
    ("don", "Don"),
    ("cession", "Cession (vente)"),
    ("transfert", "Transfert à un autre établissement"),
    ("desaffectation", "Désaffectation"),
];
pub const DECISIONS: [(&str, &str); 4] = [
    ("", "Pas encore de décision"),
    (
        "deliberation_ca",
        "Délibération du conseil d'administration",
    ),
    ("decision_organisme", "Décision de l'organisme de gestion"),
    ("decision_collectivite", "Décision de la collectivité"),
];
pub const METHODES: [(&str, &str); 4] = [
    ("reinitialisation", "Réinitialisation complète"),
    ("effacement_certifie", "Effacement certifié"),
    ("destruction_support", "Destruction du support"),
    ("sans_donnees", "Appareil sans aucune donnée stockée"),
];

pub fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

fn libelle_manque(m: &str) -> &'static str {
    match m {
        "decision" => "décision",
        "effacement" => "effacement des données",
        "proprietaire" => "propriétaire",
        "decision_proprietaire" => "décision du propriétaire",
        _ => "—",
    }
}

pub fn ligne_sortie_bien(b: &SortieBienDto, proposee: bool) -> String {
    let proprietaire = b
        .proprietaire
        .as_deref()
        .map(|p| cherche(&PROPRIETAIRES, p))
        .unwrap_or("non renseigné");
    let mut s = format!(
        "{} · {} · propriétaire : {proprietaire}",
        b.etiquette, b.libelle
    );
    if proposee {
        s.push_str(" · PROPOSÉ À LA RÉFORME");
    }
    if b.numerique {
        match b.efface_le {
            Some(d) => s.push_str(&format!(" · données effacées le {}", jour(d))),
            None => s.push_str(" · effacement des données non attesté"),
        }
    }
    if b.prete {
        s.push_str(" · prêté");
    }
    s
}

pub fn ligne_sortie(t: &SortieTraceDto) -> String {
    let mut s = format!(
        "{} · {} · sorti le {} · {}",
        t.etiquette,
        t.libelle,
        jour(t.sorti_le),
        cherche(&DEVENIRS, &t.devenir)
    );
    if let (Some(k), Some(r), Some(d)) = (&t.decision_type, &t.decision_reference, t.decision_date)
    {
        s.push_str(&format!(" · {} {r} du {}", cherche(&DECISIONS, k), jour(d)));
    }
    if let Some(m) = &t.derogation_motif {
        let manques: Vec<&str> = t.manques.iter().map(|m| libelle_manque(m)).collect();
        s.push_str(&format!(
            " · dérogation de la direction ({}) : {m}",
            manques.join(", ")
        ));
    }
    s
}

/// Compose la demande de sortie. La décision est entière ou absente ; le serveur juge le reste.
pub fn composer_sortie(
    version: i32,
    devenir: &str,
    decision_type: &str,
    reference: &str,
    date: &str,
    motif: &str,
) -> Result<SortieSaisieDto, String> {
    let non_vide = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
    let (decision_type, decision_reference, decision_date) = if decision_type.is_empty() {
        (None, None, None)
    } else {
        let r = non_vide(reference).ok_or("Indiquez la référence de la décision.")?;
        let d = chrono::NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
            .map_err(|_| "Indiquez la date de la décision.")?;
        (Some(decision_type.to_string()), Some(r), Some(d))
    };
    Ok(SortieSaisieDto {
        version,
        devenir: devenir.to_string(),
        decision_type,
        decision_reference,
        decision_date,
        derogation_motif: non_vide(motif),
    })
}

pub fn libelle_etat_demande(e: &str) -> &'static str {
    match e {
        "ouverte" => "Ouverte",
        "en_cours" => "En cours",
        "resolue" => "Résolue",
        "refusee" => "Refusée",
        _ => "—",
    }
}

pub fn ligne_bien(b: &BienDto) -> String {
    let mut s = format!(
        "{} · {} · {} · {}",
        b.etiquette,
        b.libelle,
        libelle_categorie(&b.categorie),
        libelle_etat_bien(&b.etat)
    );
    if b.prete {
        s.push_str(" · prêté");
    }
    if b.reservable {
        s.push_str(" · réservable");
    }
    if let Some(l) = b.lieu_libelle.as_deref() {
        s.push_str(&format!(" · {l}"));
    }
    s
}

fn jour(d: chrono::NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn ligne_pret(p: &PretDto) -> String {
    let qui = if p.classe_id.is_some() {
        match p.classe_libelle.as_deref() {
            Some(c) if !c.is_empty() => format!("la classe {c}"),
            _ => "une classe".to_string(),
        }
    } else if p.eleve_id.is_some() {
        "un(e) élève".to_string()
    } else {
        "un(e) agent".to_string()
    };
    let mut s = format!(
        "{} · {} · prêté à {qui} depuis le {} · retour prévu le {}",
        p.etiquette,
        p.libelle,
        jour(p.debut),
        jour(p.retour_prevu)
    );
    if p.en_retard {
        s.push_str(" · EN RETARD");
    }
    s
}

pub fn ligne_demande(i: &InterventionDto) -> String {
    let cible = i
        .lieu_libelle
        .clone()
        .unwrap_or_else(|| "Bien de l'inventaire".into());
    format!(
        "{} · {} · {} · {} · {}",
        libelle_nature(&i.nature),
        libelle_urgence(&i.urgence),
        cible,
        i.description,
        libelle_etat_demande(&i.etat)
    )
}

/// Une demande encore à traiter par le gestionnaire.
pub fn a_suivre(i: &InterventionDto) -> bool {
    matches!(i.etat.as_str(), "ouverte" | "en_cours")
}

pub fn composer_bien(
    etiquette: &str,
    categorie: &str,
    libelle: &str,
    serie: &str,
    lieu: &str,
) -> Result<BienSaisieDto, String> {
    if etiquette.trim().is_empty() || libelle.trim().is_empty() {
        return Err("L'étiquette et le libellé sont obligatoires.".into());
    }
    let opt = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
    Ok(BienSaisieDto {
        etiquette: etiquette.trim().to_string(),
        categorie: categorie.to_string(),
        libelle: libelle.trim().to_string(),
        numero_serie: opt(serie),
        acquis_le: None,
        lieu_libelle: opt(lieu),
    })
}

pub fn composer_signalement(
    nature: &str,
    urgence: &str,
    lieu: &str,
    description: &str,
    salle_code: &str,
) -> Result<InterventionSaisieDto, String> {
    if lieu.trim().is_empty() && salle_code.trim().is_empty() {
        return Err("Indiquez où se trouve le problème.".into());
    }
    if description.trim().is_empty() {
        return Err("Décrivez le problème en quelques mots.".into());
    }
    Ok(InterventionSaisieDto {
        bien_id: None,
        salle_code: Some(salle_code.trim().to_string()).filter(|c| !c.is_empty()),
        lieu_libelle: Some(lieu.trim().to_string()).filter(|l| !l.is_empty()),
        nature: nature.to_string(),
        urgence: Some(urgence.to_string()),
        description: description.trim().to_string(),
    })
}

pub fn ligne_emprunteur(e: &EmprunteurDto) -> String {
    let genre = if e.genre == "eleve" {
        "Élève"
    } else {
        "Agent"
    };
    match e.prenom.as_deref() {
        Some(p) if !p.is_empty() => format!("{genre} · {} {p}", e.nom),
        _ => format!("{genre} · {}", e.nom),
    }
}

/// Saisie d'un prêt : bien, emprunteur et date de retour ; le serveur juge le reste (états, unicité, date passée).
pub fn composer_pret(
    bien: &str,
    emprunteur: Option<(String, uuid::Uuid)>,
    retour: &str,
) -> Result<(uuid::Uuid, String, uuid::Uuid, String), String> {
    let bien =
        uuid::Uuid::parse_str(bien).map_err(|_| "Choisissez le bien à prêter.".to_string())?;
    let (genre, id) = emprunteur.ok_or_else(|| "Choisissez l'emprunteur.".to_string())?;
    if chrono::NaiveDate::parse_from_str(retour.trim(), "%Y-%m-%d").is_err() {
        return Err("Indiquez la date de retour prévue.".into());
    }
    Ok((bien, genre, id, retour.trim().to_string()))
}

/// Prêt à une classe : bien, classe, agent responsable (jamais un élève), retour.
pub fn composer_pret_classe(
    bien: &str,
    classe: &str,
    responsable: Option<(String, uuid::Uuid)>,
    retour: &str,
) -> Result<(uuid::Uuid, uuid::Uuid, uuid::Uuid, String), String> {
    let (bien, genre, responsable, retour) = composer_pret(bien, responsable, retour)?;
    let classe = uuid::Uuid::parse_str(classe).map_err(|_| "Choisissez la classe.".to_string())?;
    if genre == "eleve" {
        return Err(
            "Le responsable d'un prêt à une classe est un adulte de l'établissement.".into(),
        );
    }
    Ok((bien, classe, responsable, retour))
}

/// Une ligne de « Mon matériel ».
pub fn ligne_mon_pret(p: &MonPretDto) -> String {
    let mut s = format!(
        "{} · {} · à rendre le {}",
        p.libelle,
        p.etiquette,
        jour(p.retour_prevu)
    );
    if let Some(e) = &p.enfant {
        s = format!("{e} : {s}");
    }
    if p.en_retard {
        s.push_str(" · EN RETARD");
    }
    s
}

/// Une ligne du parc d'une catégorie.
pub fn ligne_parc(p: &ParcCategorieDto) -> String {
    let mut s = format!(
        "{} : {} en service, {} en réparation, {} prêté(s)",
        libelle_categorie(&p.categorie),
        p.en_service,
        p.en_reparation,
        p.prets_ouverts
    );
    if p.perdus + p.reformes > 0 {
        s.push_str(&format!(
            ", {} perdu(s) ou réformé(s)",
            p.perdus + p.reformes
        ));
    }
    if p.anciens > 0 {
        s.push_str(&format!(", {} ancien(s)", p.anciens));
    }
    s
}

/// Les points d'attention du tableau de bord, vides si tout va bien.
pub fn alertes_tableau(t: &TableauDto) -> Vec<String> {
    let mut v = Vec::new();
    if t.prets_en_retard > 0 {
        v.push(format!("{} prêt(s) en retard", t.prets_en_retard));
    }
    if t.interventions_urgentes > 0 {
        v.push(format!(
            "{} demande(s) urgente(s) à traiter",
            t.interventions_urgentes
        ));
    }
    if t.restitutions_a_faire > 0 {
        v.push(format!(
            "{} matériel(s) à récupérer après un départ d'élève",
            t.restitutions_a_faire
        ));
    }
    v
}

/// Une ligne refusée de l'import, avec son numéro dans le fichier.
pub fn ligne_erreur_import(e: &ErreurImportDto) -> String {
    format!("Ligne {} : {}", e.ligne, e.message)
}

/// Résumé d'une simulation ou d'un import, dans les mots de l'utilisateur.
pub fn resume_import(r: &ImportRapportDto) -> String {
    let mut s = if !r.erreurs.is_empty() {
        format!(
            "{} ligne(s) lue(s), {} en erreur : rien n'est importé tant que le fichier n'est pas corrigé.",
            r.lignes_lues,
            r.erreurs.len()
        )
    } else if r.crees > 0 {
        format!("{} bien(s) ajouté(s) à l'inventaire.", r.crees)
    } else {
        format!("{} bien(s) seraient ajoutés.", r.a_creer)
    };
    if !r.deja_presents.is_empty() {
        s.push_str(&format!(
            " {} étiquette(s) déjà présente(s), ignorée(s).",
            r.deja_presents.len()
        ));
    }
    s
}

/// Une réservation affichée : bien, plage (en heure de l'appareil) et intitulé ; jamais le nom d'un collègue.
pub fn ligne_reservation(r: &ReservationDto) -> String {
    let fmt = |d: chrono::DateTime<chrono::Utc>| {
        d.with_timezone(&chrono::Local)
            .format("%d/%m/%Y %H:%M")
            .to_string()
    };
    let mut s = format!(
        "{} · {} · du {} au {} · {}",
        r.etiquette,
        r.libelle,
        fmt(r.debut),
        fmt(r.fin),
        r.intitule
    );
    if r.mienne {
        s.push_str(" · ma réservation");
    }
    s
}

/// Saisie d'une réservation : bien, jour, heures de début et de fin (heures de l'établissement) et intitulé.
pub fn composer_reservation(
    bien: &str,
    jour: &str,
    de: &str,
    a: &str,
    intitule: &str,
) -> Result<ReservationSaisieDto, String> {
    let bien = uuid::Uuid::parse_str(bien)
        .map_err(|_| "Choisissez le matériel à réserver.".to_string())?;
    let j = chrono::NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez le jour.".to_string())?;
    let heure = |t: &str| chrono::NaiveTime::parse_from_str(t.trim(), "%H:%M");
    let (debut, fin) = match (heure(de), heure(a)) {
        (Ok(d), Ok(f)) => (d, f),
        _ => return Err("Indiquez l'heure de début et l'heure de fin.".into()),
    };
    if fin <= debut {
        return Err("L'heure de fin doit suivre l'heure de début.".into());
    }
    if intitule.trim().is_empty() {
        return Err("Indiquez à quoi sert la réservation.".into());
    }
    Ok(ReservationSaisieDto {
        bien_id: bien,
        debut_locale: j.and_time(debut),
        fin_locale: j.and_time(fin),
        intitule: intitule.trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bien_obligatoire() {
        assert!(composer_bien(" ", "autre", "x", "", "").is_err());
        let b = composer_bien(" T1 ", "informatique", " Tablette ", "", " Salle 3 ").unwrap();
        assert_eq!(
            (
                b.etiquette.as_str(),
                b.numero_serie,
                b.lieu_libelle.as_deref()
            ),
            ("T1", None, Some("Salle 3"))
        );
    }

    #[test]
    fn signalement() {
        assert!(composer_signalement("panne", "haute", "", "x", "").is_err());
        assert!(composer_signalement("panne", "haute", "Salle 3", " ", "").is_err());
        let s =
            composer_signalement("panne", "haute", " Salle 3 ", " Ne s'allume plus ", "").unwrap();
        assert_eq!(
            (s.lieu_libelle.as_deref(), s.description.as_str(), s.bien_id),
            (Some("Salle 3"), "Ne s'allume plus", None)
        );
    }

    #[test]
    fn pret_saisie() {
        let b = uuid::Uuid::from_u128(7);
        let e = Some(("eleve".to_string(), uuid::Uuid::from_u128(7)));
        assert!(composer_pret("x", e.clone(), "2026-12-20").is_err());
        assert!(composer_pret(&b.to_string(), None, "2026-12-20").is_err());
        assert!(composer_pret(&b.to_string(), e.clone(), "demain").is_err());
        assert!(composer_pret(&b.to_string(), e, " 2026-12-20 ").is_ok());
    }

    #[test]
    fn libelles() {
        assert_eq!(libelle_etat_bien("en_reparation"), "En réparation");
        assert_eq!(libelle_nature("zzz"), "—");
    }

    #[test]
    fn retard_visible() {
        let p = PretDto {
            id: uuid::Uuid::nil(),
            bien_id: uuid::Uuid::nil(),
            etiquette: "T1".into(),
            libelle: "Tablette".into(),
            eleve_id: Some(uuid::Uuid::nil()),
            user_id: None,
            debut: chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            retour_prevu: chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
            retour_le: None,
            etat_depart: None,
            classe_id: None,
            classe_libelle: None,
            responsable_user_id: None,
            etat_retour: None,
            en_retard: true,
        };
        assert!(ligne_pret(&p).contains("EN RETARD") && ligne_pret(&p).contains("08/12/2026"));
    }

    #[test]
    fn reservation_saisie() {
        let b = uuid::Uuid::from_u128(9).to_string();
        assert!(composer_reservation("x", "2026-12-10", "09:00", "10:00", "SVT").is_err());
        assert!(composer_reservation(&b, "demain", "09:00", "10:00", "SVT").is_err());
        assert!(composer_reservation(&b, "2026-12-10", "10:00", "09:00", "SVT").is_err());
        assert!(composer_reservation(&b, "2026-12-10", "09:00", "10:00", " ").is_err());
        let r = composer_reservation(&b, "2026-12-10", "09:00", "10:30", " SVT ").unwrap();
        assert_eq!(r.intitule, "SVT");
        assert_eq!(r.fin_locale.format("%H:%M").to_string(), "10:30");
    }

    #[test]
    fn resume_de_l_import() {
        let mut r = ImportRapportDto {
            lignes_lues: 3,
            a_creer: 2,
            deja_presents: vec!["A1".into()],
            erreurs: vec![],
            crees: 0,
        };
        assert!(
            resume_import(&r).contains("2 bien(s) seraient ajoutés")
                && resume_import(&r).contains("1 étiquette")
        );
        r.crees = 2;
        assert!(resume_import(&r).starts_with("2 bien(s) ajouté(s)"));
        r.erreurs.push(ErreurImportDto {
            ligne: 4,
            message: "x".into(),
        });
        assert!(resume_import(&r).contains("rien n'est importé"));
        assert_eq!(ligne_erreur_import(&r.erreurs[0]), "Ligne 4 : x");
    }

    #[test]
    fn tableau_alertes() {
        let mut t = TableauDto {
            parc: vec![],
            prets_en_retard: 0,
            interventions_ouvertes: 2,
            interventions_urgentes: 0,
            reservations_a_venir: 1,
            restitutions_a_faire: 0,
            age_ancien_annees: 8,
        };
        assert!(alertes_tableau(&t).is_empty());
        t.prets_en_retard = 3;
        t.restitutions_a_faire = 1;
        assert_eq!(alertes_tableau(&t).len(), 2);
        let p = ParcCategorieDto {
            categorie: "informatique".into(),
            total: 5,
            en_service: 3,
            en_reparation: 1,
            perdus: 1,
            reformes: 0,
            prets_ouverts: 2,
            anciens: 1,
        };
        let l = ligne_parc(&p);
        assert!(
            l.contains("3 en service") && l.contains("1 perdu(s)") && l.contains("1 ancien(s)")
        );
    }

    #[test]
    fn sortie_decision_entiere_ou_absente() {
        let s = composer_sortie(3, "d3e", "", "ignorée", "", "  ").unwrap();
        assert!(
            s.decision_type.is_none()
                && s.decision_reference.is_none()
                && s.derogation_motif.is_none()
        );
        assert!(composer_sortie(3, "d3e", "deliberation_ca", " ", "2026-12-01", "").is_err());
        assert!(composer_sortie(3, "d3e", "deliberation_ca", "DEL-14", "", "").is_err());
        let s = composer_sortie(3, "don", "deliberation_ca", "DEL-14", "2026-12-01", "").unwrap();
        assert_eq!(s.decision_reference.as_deref(), Some("DEL-14"));
    }
}
