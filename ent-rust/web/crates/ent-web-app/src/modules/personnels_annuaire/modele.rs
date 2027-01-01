//! Logique d'écran pure de l'annuaire du personnel et de la fiche agent (socle 6, lots P1 et P11a) : libellés, tons,
//! filtres d'état, lignes de la fiche. Aucune règle métier : le serveur décide ce qui est lisible (téléphone jamais
//! rendu, motif d'identité restreinte, contacts d'urgence réservés).

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::personnels::{
    AgentResumeDto, EngagementDto, IdentifiantAgentBody, InvitationDto, QualificationDto,
};
use ent_types::personnels_renouvellement::RenouvellementDto;
use ent_web_ui::TonEtat;

/// Filtres d'état de l'annuaire : (valeur du `<select>`, états demandés au serveur, libellé).
pub const FILTRES_ETAT: [(&str, &str, &str); 4] = [
    ("actifs", "actif", "Agents en poste"),
    ("presents", "actif,suspendu", "En poste ou suspendus"),
    ("prevus", "prevu", "Arrivées prévues"),
    ("partis", "parti", "Anciens agents"),
];

pub fn options_filtres() -> Vec<(String, String)> {
    FILTRES_ETAT
        .iter()
        .map(|(v, _, l)| (v.to_string(), l.to_string()))
        .collect()
}

/// États à envoyer au serveur pour une valeur de filtre (défaut : agents en poste).
pub fn etats_du_filtre(valeur: &str) -> &'static str {
    FILTRES_ETAT
        .iter()
        .find(|(v, _, _)| *v == valeur)
        .map(|(_, e, _)| *e)
        .unwrap_or("actif")
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "prevu" => "Arrivée prévue",
        "actif" => "En poste",
        "suspendu" => "Suspendu",
        "parti" => "Parti",
        _ => "État inconnu",
    }
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "actif" => TonEtat::Ok,
        "prevu" => TonEtat::Info,
        "suspendu" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub use ent_types::personnels_installation::libelle_nature_engagement as libelle_nature;

pub fn libelle_alerte(code: &str) -> &'static str {
    match code {
        "nature_a_preciser" => "Nature à préciser",
        "meme_employeur_simultane" => "Deux engagements simultanés chez le même employeur",
        "fin_a_saisir" => "Date de fin à saisir",
        _ => "Alerte inconnue",
    }
}

pub fn libelle_motif_fin(code: &str) -> &'static str {
    match code {
        "fin_contrat" => "Fin de contrat",
        "fin_periode_essai" => "Fin de période d'essai",
        "demission" => "Démission",
        "rupture_conventionnelle" => "Rupture conventionnelle",
        "licenciement" => "Licenciement",
        "abandon_de_poste" => "Abandon de poste",
        "retraite" => "Départ à la retraite",
        "mutation" => "Mutation",
        "detachement" => "Détachement",
        "fin_mission" => "Fin de mission",
        "radiation" => "Radiation",
        "deces" => "Décès",
        "autre" => "Autre motif",
        _ => "Motif inconnu",
    }
}

pub fn libelle_systeme(code: &str) -> &'static str {
    match code {
        "sts" => "STS",
        "aaf_jointure" => "AAF (jointure)",
        "guichet_agents" => "Guichet agents",
        "gar" => "GAR",
        "edt_logiciel" => "Logiciel d'emploi du temps",
        "ancien_logiciel" => "Ancien logiciel",
        "annuaire_entreprise" => "Annuaire d'entreprise",
        _ => "Système inconnu",
    }
}

/// Systèmes dont un identifiant se saisit sur la fiche (liste du serveur).
pub const SYSTEMES_IDENTIFIANT: [&str; 7] = [
    "sts",
    "aaf_jointure",
    "guichet_agents",
    "gar",
    "edt_logiciel",
    "ancien_logiciel",
    "annuaire_entreprise",
];

pub fn saisie_identifiant(systeme: &str, valeur: &str) -> Result<IdentifiantAgentBody, String> {
    let v = valeur.trim();
    if v.is_empty() || v.chars().count() > 200 {
        return Err("Saisissez l'identifiant (200 caractères au plus).".into());
    }
    Ok(IdentifiantAgentBody {
        systeme: systeme.to_string(),
        valeur: v.to_string(),
    })
}

/// « 01/09/2026 → 31/08/2027 » ou « depuis le 01/09/2026 » (période ouverte).
pub fn periode(du: NaiveDate, au: Option<NaiveDate>) -> String {
    match au {
        Some(fin) => format!("{} → {}", du.format("%d/%m/%Y"), fin.format("%d/%m/%Y")),
        None => format!("depuis le {}", du.format("%d/%m/%Y")),
    }
}

/// Résumé d'un engagement pour la fiche : nature, quotité, période.
pub fn phrase_engagement(e: &EngagementDto) -> String {
    let quotite = e
        .quotite_pct
        .map(|q| format!(", {q:.0} %"))
        .unwrap_or_default();
    format!(
        "{}{quotite} — {}",
        libelle_nature(&e.nature),
        periode(e.du, e.au)
    )
}

/// Un engagement est « en cours » s'il a commencé et n'est pas terminé à `jour`.
pub fn engagement_en_cours(e: &EngagementDto, jour: NaiveDate) -> bool {
    e.du <= jour && e.au.is_none_or(|fin| fin >= jour)
}

pub fn phrase_qualification(q: &QualificationDto) -> String {
    let base = match (&q.precision, libelle_qualification(&q.code)) {
        (Some(p), "Autre") => p.clone(),
        (Some(p), l) => format!("{l} : {p}"),
        (None, l) => l.to_string(),
    };
    match q.valable_jusqu_au {
        Some(d) if q.expiree => format!("{base} (expirée depuis le {})", d.format("%d/%m/%Y")),
        Some(d) => format!("{base} (valable jusqu'au {})", d.format("%d/%m/%Y")),
        None => base,
    }
}

/// Ligne d'annuaire : nom puis fonction. L'identité restreinte est annoncée sans dire pourquoi.
pub fn sous_titre(a: &AgentResumeDto) -> String {
    a.fonction_libelle
        .clone()
        .unwrap_or_else(|| "Fonction non renseignée".to_string())
}

/// Profils de base que l'accès peut recevoir à l'invitation (la hiérarchie des comptes reste jugée par le serveur).
pub const PROFILS_INVITATION: [(&str, &str); 8] = [
    ("prof", "Enseignant"),
    ("cpe", "Vie scolaire (CPE)"),
    ("accueil", "Accueil"),
    ("infirmerie", "Infirmerie"),
    ("psy", "Psychologue"),
    ("administratif", "Administratif"),
    ("direction", "Direction"),
    ("admin", "Administration"),
];

pub fn options_profils() -> Vec<(String, String)> {
    PROFILS_INVITATION
        .iter()
        .map(|(v, l)| (v.to_string(), l.to_string()))
        .collect()
}

pub fn libelle_profil(code: &str) -> &'static str {
    PROFILS_INVITATION
        .iter()
        .find(|(v, _)| *v == code)
        .map(|(_, l)| *l)
        .unwrap_or("Profil inconnu")
}

pub fn libelle_canal(code: &str) -> &'static str {
    match code {
        "email" => "Par e-mail",
        "qr" => "Au guichet (QR code)",
        _ => "Canal inconnu",
    }
}

pub fn libelle_etat_invitation(etat: &str) -> &'static str {
    match etat {
        "en_attente" => "En attente",
        "expiree" => "Expirée",
        "utilisee" => "Acceptée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn ton_etat_invitation(etat: &str) -> TonEtat {
    match etat {
        "en_attente" => TonEtat::Info,
        "utilisee" => TonEtat::Ok,
        "expiree" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// On annule une invitation encore en attente.
pub fn peut_annuler(i: &InvitationDto) -> bool {
    i.etat == "en_attente"
}

/// La relance renvoie un e-mail : seulement pour une invitation par e-mail, en attente ou expirée.
pub fn peut_relancer(i: &InvitationDto) -> bool {
    i.canal == "email" && matches!(i.etat.as_str(), "en_attente" | "expiree")
}

/// L'invitation par e-mail n'est possible que si une adresse est connue de la fiche.
pub fn peut_inviter_par_email(email: Option<&str>) -> bool {
    email.is_some_and(|m| !m.trim().is_empty())
}

pub fn phrase_invitation(i: &InvitationDto) -> String {
    let adresse = i
        .email_masque
        .as_deref()
        .map(|m| format!(" à {m}"))
        .unwrap_or_default();
    format!(
        "{}{adresse} — profil {} — expire le {}",
        libelle_canal(&i.canal),
        libelle_profil(&i.profil).to_lowercase(),
        i.expire_le.format("%d/%m/%Y")
    )
}

// ---------------------------------------------------------------------------------------------
// Gestes de la fiche (accès, engagements, qualifications)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GesteAcces {
    Fermer,
    Suspendre,
    Rouvrir,
    RetirerPasskeys,
}

pub fn libelle_acces(etat: &str) -> &'static str {
    match etat {
        "ouvert" => "Accès ouvert",
        "suspendu" => "Accès suspendu",
        "ferme" => "Accès fermé",
        _ => "État de l'accès inconnu",
    }
}

pub fn ton_acces(etat: &str) -> TonEtat {
    match etat {
        "ouvert" => TonEtat::Ok,
        "suspendu" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn options_motifs_acces(g: GesteAcces) -> Vec<(String, String)> {
    match g {
        GesteAcces::Fermer => options(&[
            ("depart", "Départ de l'établissement"),
            ("fin_contrat", "Fin de contrat"),
            ("mutation", "Mutation"),
            ("erreur", "Compte ouvert par erreur"),
            ("autre", "Autre motif"),
        ]),
        GesteAcces::Suspendre => options(&[
            ("conservatoire", "Mesure conservatoire"),
            ("conge", "Congé"),
            ("autre", "Autre motif"),
        ]),
        GesteAcces::Rouvrir | GesteAcces::RetirerPasskeys => vec![],
    }
}

/// Ce que le geste entraîne, en toutes lettres.
pub fn message_geste_acces(g: GesteAcces, nom: &str) -> String {
    match g {
        GesteAcces::Fermer => format!("{nom} ne pourra plus se connecter et ses sessions sont closes tout de suite. Son travail (notes, cahier de textes, messages) est conservé. Vous pourrez rouvrir l'accès."),
        GesteAcces::Suspendre => format!("{nom} ne pourra plus se connecter tant que l'accès n'est pas rouvert. Ses sessions sont closes tout de suite, rien n'est effacé."),
        GesteAcces::Rouvrir => format!("{nom} pourra de nouveau se connecter avec ses identifiants habituels, sans nouvelle invitation."),
        GesteAcces::RetirerPasskeys => format!("Toutes les passkeys de {nom} sont retirées. Vérifiez d'abord son identité de vive voix : c'est ce qu'un usurpateur demanderait. La personne est prévenue par e-mail."),
    }
}

pub fn phrase_retrait(retirees: u64, effectif_le: Option<DateTime<Utc>>) -> String {
    match effectif_le {
        Some(d) => format!(
            "Retrait demandé : il prendra effet le {}. La personne est prévenue.",
            d.with_timezone(&chrono::Local).format("%d/%m/%Y à %H:%M")
        ),
        None if retirees == 0 => "Aucune passkey à retirer.".into(),
        None => {
            "Passkeys retirées. La personne en enregistre une nouvelle à sa prochaine connexion."
                .into()
        }
    }
}

pub fn lire_date(saisie: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d").ok()
}

pub fn ecrire_date(d: Option<NaiveDate>) -> String {
    d.map(|d| d.to_string()).unwrap_or_default()
}

/// Gestes qui ont un sens dans l'état de l'engagement (le plus courant d'abord).
pub fn gestes_possibles(e: &EngagementDto) -> Vec<&'static str> {
    let mut g = Vec::new();
    if e.suspendu {
        g.push("reprendre");
    }
    if e.au.is_some() {
        g.push("renouveler");
        g.push("prolonger");
    }
    g.push("terminer");
    if !e.suspendu {
        g.push("suspendre");
    }
    g.push("corriger");
    g
}

pub fn options_gestes(gestes: &[&'static str]) -> Vec<(String, String)> {
    gestes
        .iter()
        .map(|g| {
            let l = match *g {
                "renouveler" => "Renouveler jusqu'au…",
                "prolonger" => "Retirer la date de fin",
                "terminer" => "Fixer la fin",
                "suspendre" => "Suspendre (congé, détachement…)",
                "reprendre" => "Reprise du travail",
                _ => "Annuler cette ligne (saisie par erreur)",
            };
            (g.to_string(), l.to_string())
        })
        .collect()
}

pub fn options_motifs_suspension() -> Vec<(String, String)> {
    options(&[
        ("conge_parental", "Congé parental"),
        ("conge_long", "Congé long"),
        ("disponibilite", "Disponibilité"),
        ("detachement", "Détachement"),
        ("formation", "Formation"),
        ("autre", "Autre motif"),
    ])
}

pub fn options_motifs_restreinte() -> Vec<(String, String)> {
    options(&[
        ("menace", "Menace"),
        ("protection_judiciaire", "Protection judiciaire"),
        ("autre", "Autre raison"),
    ])
}

pub fn options_civilite() -> Vec<(String, String)> {
    options(&[("", "Non renseignée"), ("mme", "Madame"), ("m", "Monsieur")])
}

const QUALIFICATIONS: [(&str, &str); 14] = [
    ("secourisme", "Secourisme (PSC)"),
    ("sst", "Sauveteur secouriste du travail (SST)"),
    ("encadrement_sortie", "Encadrement de sorties"),
    ("surveillance_baignade", "Surveillance de baignade"),
    ("bnssa", "BNSSA"),
    ("bafa", "BAFA"),
    ("permis_b", "Permis B"),
    ("permis_transport", "Permis transport de personnes"),
    ("habilitation_electrique", "Habilitation électrique"),
    ("ssiap", "Sécurité incendie (SSIAP)"),
    ("caces", "Conduite d'engins (CACES)"),
    ("haccp", "Hygiène alimentaire (HACCP)"),
    ("langue", "Langue"),
    ("autre", "Autre"),
];

/// Durées d'un accès de secours (48 h au plus).
pub fn options_secours() -> Vec<(String, String)> {
    [
        ("12", "La journée (12 h)"),
        ("24", "24 heures"),
        ("48", "48 heures"),
    ]
    .map(|(v, l)| (v.to_string(), l.to_string()))
    .to_vec()
}

pub fn options_qualifications() -> Vec<(String, String)> {
    options(&QUALIFICATIONS)
}

pub fn libelle_qualification(code: &str) -> &'static str {
    QUALIFICATIONS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Qualification", |(_, l)| l)
}

/// Résultat ou aperçu d'un renouvellement : ce qui prend fin à la même date reste à reprendre à la main.
pub fn phrase_renouvellement(r: &RenouvellementDto) -> String {
    let a = &r.a_renouveler;
    let restes: Vec<String> = [
        (a.interventions, "service", "services"),
        (a.missions, "mission", "missions"),
        (a.responsabilites_groupes, "groupe", "groupes"),
        (a.equipes, "équipe", "équipes"),
    ]
    .iter()
    .filter(|(n, _, _)| *n > 0)
    .map(|(n, un, des)| format!("{n} {}", if *n == 1 { un } else { des }))
    .collect();
    let mut p = format!(
        "Engagement {} jusqu'au {}.",
        if r.applique {
            "renouvelé"
        } else {
            "à renouveler"
        },
        r.au.format("%d/%m/%Y")
    );
    if r.acces_rouvert {
        p.push_str(" Son accès est rouvert.");
    }
    if !restes.is_empty() {
        p.push_str(&format!(
            " À reprendre ensuite, car leur fin ne bouge pas : {}.",
            restes.join(", ")
        ));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn jour(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn engagement(du: NaiveDate, au: Option<NaiveDate>, quotite: Option<f64>) -> EngagementDto {
        EngagementDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            du,
            au,
            nature: "contractuel".into(),
            employeur_type: "etat".into(),
            employeur_organisme_id: None,
            quotite_pct: quotite,
            jours_travailles: None,
            heures_dues_hebdo: None,
            motif_arrivee: None,
            motif_fin: None,
            referent_agent_id: None,
            remplace_agent_id: None,
            installe_le: None,
            suspendu: false,
            suspensions: vec![],
            alertes: vec![],
        }
    }

    #[test]
    fn chaque_filtre_demande_les_bons_etats() {
        assert_eq!(etats_du_filtre("actifs"), "actif");
        assert_eq!(etats_du_filtre("presents"), "actif,suspendu");
        assert_eq!(etats_du_filtre("partis"), "parti");
        assert_eq!(etats_du_filtre("n'importe quoi"), "actif");
        assert_eq!(options_filtres().len(), FILTRES_ETAT.len());
    }

    #[test]
    fn etats_natures_alertes_ont_un_libelle() {
        for e in ["prevu", "actif", "suspendu", "parti"] {
            assert_ne!(libelle_etat(e), "État inconnu", "{e}");
        }
        assert_eq!(ton_etat("actif"), TonEtat::Ok);
        assert_eq!(ton_etat("suspendu"), TonEtat::Avertissement);
        for n in ["titulaire", "aed", "aesh", "a_preciser", "service_civique"] {
            assert_ne!(libelle_nature(n), "Nature inconnue", "{n}");
        }
        for a in [
            "nature_a_preciser",
            "meme_employeur_simultane",
            "fin_a_saisir",
        ] {
            assert_ne!(libelle_alerte(a), "Alerte inconnue", "{a}");
        }
        assert_eq!(libelle_systeme("gar"), "GAR");
        assert_eq!(libelle_motif_fin("retraite"), "Départ à la retraite");
        assert_eq!(libelle_motif_fin("x"), "Motif inconnu");
    }

    #[test]
    fn la_periode_dit_si_elle_est_ouverte() {
        assert_eq!(periode(jour(9, 1), None), "depuis le 01/09/2026");
        assert_eq!(
            periode(jour(9, 1), Some(jour(12, 31))),
            "01/09/2026 → 31/12/2026"
        );
    }

    #[test]
    fn un_engagement_se_resume_avec_sa_quotite() {
        let e = engagement(jour(9, 1), None, Some(80.0));
        assert_eq!(
            phrase_engagement(&e),
            "Contractuel, 80 % — depuis le 01/09/2026"
        );
        let sans = engagement(jour(9, 1), Some(jour(12, 31)), None);
        assert!(phrase_engagement(&sans).starts_with("Contractuel — 01/09/2026"));
    }

    #[test]
    fn un_engagement_est_en_cours_entre_ses_bornes() {
        let e = engagement(jour(9, 1), Some(jour(12, 31)), None);
        assert!(engagement_en_cours(&e, jour(9, 1)));
        assert!(engagement_en_cours(&e, jour(12, 31)));
        assert!(!engagement_en_cours(&e, jour(8, 31)));
        assert!(!engagement_en_cours(
            &e,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
        ));
        assert!(engagement_en_cours(
            &engagement(jour(9, 1), None, None),
            jour(11, 1)
        ));
    }

    #[test]
    fn une_qualification_dit_si_elle_est_expiree() {
        let mut q = QualificationDto {
            id: Uuid::nil(),
            code: "sst".into(),
            precision: Some("recyclage 2026".into()),
            obtenue_le: None,
            valable_jusqu_au: Some(jour(6, 30)),
            expiree: true,
        };
        assert_eq!(
            phrase_qualification(&q),
            "Sauveteur secouriste du travail (SST) : recyclage 2026 (expirée depuis le 30/06/2026)"
        );
        q.expiree = false;
        assert!(phrase_qualification(&q).contains("valable jusqu'au 30/06/2026"));
        q.valable_jusqu_au = None;
        q.precision = None;
        assert_eq!(
            phrase_qualification(&q),
            "Sauveteur secouriste du travail (SST)"
        );
    }

    fn invitation(canal: &str, etat: &str) -> InvitationDto {
        InvitationDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            canal: canal.into(),
            profil: "prof".into(),
            etat: etat.into(),
            email_masque: Some("a***@ecole.fr".into()),
            cree_le: chrono::Utc::now(),
            expire_le: chrono::DateTime::parse_from_rfc3339("2026-12-11T10:00:00Z")
                .unwrap()
                .to_utc(),
            utilisee_le: None,
            annulee_le: None,
            rattachement_identite_existante: false,
        }
    }

    #[test]
    fn une_invitation_s_annule_en_attente_et_se_relance_par_email() {
        assert!(peut_annuler(&invitation("email", "en_attente")));
        assert!(!peut_annuler(&invitation("email", "expiree")));
        assert!(peut_relancer(&invitation("email", "expiree")));
        assert!(peut_relancer(&invitation("email", "en_attente")));
        assert!(!peut_relancer(&invitation("qr", "expiree")));
        assert!(!peut_relancer(&invitation("email", "utilisee")));
        assert!(!peut_relancer(&invitation("email", "annulee")));
    }

    #[test]
    fn l_invitation_par_email_exige_une_adresse() {
        assert!(peut_inviter_par_email(Some("a@ecole.fr")));
        assert!(!peut_inviter_par_email(Some("  ")));
        assert!(!peut_inviter_par_email(None));
    }

    #[test]
    fn profils_canaux_et_etats_d_invitation_ont_un_libelle() {
        assert_eq!(options_profils().len(), PROFILS_INVITATION.len());
        assert_eq!(libelle_profil("accueil"), "Accueil");
        assert_eq!(libelle_profil("x"), "Profil inconnu");
        assert_eq!(libelle_canal("qr"), "Au guichet (QR code)");
        for e in ["en_attente", "expiree", "utilisee", "annulee"] {
            assert_ne!(libelle_etat_invitation(e), "État inconnu", "{e}");
        }
        assert_eq!(ton_etat_invitation("utilisee"), TonEtat::Ok);
        assert_eq!(
            phrase_invitation(&invitation("email", "en_attente")),
            "Par e-mail à a***@ecole.fr — profil enseignant — expire le 11/12/2026"
        );
    }

    #[test]
    fn les_gestes_suivent_l_etat_de_l_engagement() {
        let ouvert = engagement(jour(9, 1), None, None);
        assert_eq!(
            gestes_possibles(&ouvert),
            ["terminer", "suspendre", "corriger"]
        );
        let mut borne = engagement(jour(9, 1), Some(jour(12, 31)), None);
        assert_eq!(gestes_possibles(&borne)[0], "renouveler");
        borne.suspendu = true;
        assert_eq!(gestes_possibles(&borne)[0], "reprendre");
        assert!(!gestes_possibles(&borne).contains(&"suspendre"));
        for (_, l) in options_gestes(&["renouveler", "prolonger", "suspendre", "reprendre"]) {
            assert!(!l.contains("par erreur"), "{l}");
        }
    }

    #[test]
    fn un_renouvellement_annonce_ce_qui_reste_a_reprendre() {
        use ent_types::personnels_renouvellement::ARenouvelerDto;
        let mut r = RenouvellementDto {
            engagement: engagement(jour(9, 1), Some(jour(12, 31)), None),
            au_avant: jour(12, 31),
            au: NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
            applique: false,
            acces_avant: "ouvert".into(),
            acces_rouvert: false,
            a_renouveler: ARenouvelerDto::default(),
        };
        assert_eq!(
            phrase_renouvellement(&r),
            "Engagement à renouveler jusqu'au 31/08/2027."
        );
        r.applique = true;
        r.acces_rouvert = true;
        r.a_renouveler.interventions = 2;
        r.a_renouveler.missions = 1;
        let p = phrase_renouvellement(&r);
        assert!(p.contains("renouvelé") && p.contains("rouvert"));
        assert!(p.contains("2 services, 1 mission."));
    }

    #[test]
    fn les_dates_de_formulaire_se_lisent_et_s_ecrivent() {
        assert_eq!(lire_date("2026-09-01"), Some(jour(9, 1)));
        assert_eq!(lire_date(""), None);
        assert_eq!(ecrire_date(Some(jour(9, 1))), "2026-09-01");
        assert_eq!(ecrire_date(None), "");
    }

    #[test]
    fn retirer_des_passkeys_dit_quand_cela_prend_effet() {
        assert!(phrase_retrait(2, None).contains("retirées"));
        assert!(phrase_retrait(0, None).contains("Aucune"));
        assert!(phrase_retrait(0, Some(Utc::now())).contains("prendra effet"));
        assert!(message_geste_acces(GesteAcces::RetirerPasskeys, "A").contains("identité"));
    }

    #[test]
    fn l_identifiant_sts_se_saisit_tel_que_le_serveur_l_attend() {
        let b = saisie_identifiant("sts", "  1234 ").unwrap();
        assert_eq!((b.systeme.as_str(), b.valeur.as_str()), ("sts", "1234"));
        assert!(saisie_identifiant("sts", " ").is_err());
        for s in SYSTEMES_IDENTIFIANT {
            assert_ne!(libelle_systeme(s), "Système inconnu");
        }
    }
}
