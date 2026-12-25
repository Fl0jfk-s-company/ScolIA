//! Logique d'écran pure du circuit d'achat d'une sortie (transporteurs, devis, commande) : libellés,
//! gestes proposés selon l'état lu et contrôles de saisie. Le serveur revérifie chaque geste.

use ent_types::voyages_achats::{
    AchatsDto, CommandeAchatDto, DevisDto, EnvoiDto, PrestataireChoixDto, PrestataireDto,
    PrestataireSaisieDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub const CATEGORIES_PRESTATAIRE: [(&str, &str); 5] = [
    ("transporteur", "Transporteur"),
    ("hebergeur", "Hébergeur"),
    ("agence", "Agence de voyages"),
    ("lieu", "Lieu de visite"),
    ("autre", "Autre"),
];

pub fn libelle_categories(c: &[String]) -> String {
    c.iter()
        .map(|x| {
            CATEGORIES_PRESTATAIRE
                .iter()
                .find(|(code, _)| code == x)
                .map_or(x.as_str(), |(_, l)| l)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Le bloc « Transport et prestataires » a-t-il lieu d'être pour cette sortie ?
pub fn bloc_utile(besoin_car: bool, forme: &str, a: &AchatsDto) -> bool {
    besoin_car
        || forme == "voyage"
        || !a.devis.is_empty()
        || !a.envois.is_empty()
        || !a.commandes.is_empty()
}

/// Demandes, relances, choix et tri des devis : pendant la préparation du dossier.
pub fn etape_achats(etat: &str) -> bool {
    matches!(etat, "preparation" | "a_signer")
}

/// Un devis se saisit pendant la préparation, ou après commande (il est alors classé à part).
pub fn peut_saisir_devis(etat: &str, a: &AchatsDto) -> bool {
    a.peut_gerer
        && !matches!(etat, "close" | "refusee" | "annulee")
        && (etape_achats(etat) || a.commandes.iter().any(|c| c.statut != "annulee"))
}

pub fn libelle_statut_devis(s: &str) -> &'static str {
    match s {
        "a_confirmer" => "Montant à confirmer",
        "recu" => "Reçu",
        "choisi" => "Retenu",
        "signe" => "Signé",
        "ecarte" => "Écarté",
        "apres_commande" => "Reçu après la commande",
        _ => "État inconnu",
    }
}

pub fn ton_statut_devis(s: &str) -> TonEtat {
    match s {
        "signe" | "choisi" => TonEtat::Ok,
        "a_confirmer" => TonEtat::Avertissement,
        _ => TonEtat::default(),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestesDevis {
    pub confirmer_montant: bool,
    pub choisir: bool,
    pub ecarter: bool,
}

pub fn gestes_devis(etat: &str, a: &AchatsDto, d: &DevisDto) -> GestesDevis {
    if !a.peut_gerer || !etape_achats(etat) {
        return GestesDevis::default();
    }
    let signe = a.devis.iter().any(|x| x.statut == "signe");
    GestesDevis {
        confirmer_montant: matches!(d.statut.as_str(), "a_confirmer" | "recu"),
        choisir: !signe && d.statut == "recu" && d.montant_centimes.is_some(),
        ecarter: matches!(d.statut.as_str(), "a_confirmer" | "recu" | "choisi"),
    }
}

/// Le devis que la direction peut signer maintenant : retenu, montant confirmé, empreinte lue.
pub fn devis_a_signer<'a>(etat: &str, a: &'a AchatsDto) -> Option<&'a DevisDto> {
    if etat != "a_signer" || !a.peut_signer {
        return None;
    }
    a.devis
        .iter()
        .find(|d| d.statut == "choisi" && d.montant_centimes.is_some() && d.empreinte.is_some())
}

/// Phrase affichée quand la signature est attendue de l'appelant mais impossible.
pub fn signature_bloquee(etat: &str, a: &AchatsDto) -> Option<&'static str> {
    (etat == "a_signer" && a.peut_signer && devis_a_signer(etat, a).is_none())
        .then_some("Aucun devis retenu avec un montant confirmé : retenez-en un avant de signer.")
}

pub fn libelle_type_envoi(t: &str) -> &'static str {
    match t {
        "demande_devis" => "Demande de devis",
        "relance" => "Relance",
        "bon_commande" => "Bon de commande",
        "avenant" => "Avenant",
        _ => "Message",
    }
}

pub fn libelle_statut_envoi(s: &str) -> &'static str {
    match s {
        "a_envoyer" => "En attente d'envoi",
        "envoye" => "Envoyé",
        "echec" => "Échec de l'envoi",
        "annule" => "Annulé",
        _ => "État inconnu",
    }
}

/// Noms des prestataires à qui une relance partirait (demande partie, aucun devis reçu).
pub fn a_relancer(envois: &[EnvoiDto], devis: &[DevisDto]) -> Vec<String> {
    let mut vus: Vec<Uuid> = Vec::new();
    let mut noms = Vec::new();
    for e in envois {
        let repondu = devis.iter().any(|d| d.prestataire_id == e.prestataire_id);
        let en_attente = envois.iter().any(|r| {
            r.prestataire_id == e.prestataire_id && r.type_ == "relance" && r.statut == "a_envoyer"
        });
        if e.type_ == "demande_devis"
            && e.statut == "envoye"
            && !repondu
            && !en_attente
            && !vus.contains(&e.prestataire_id)
        {
            vus.push(e.prestataire_id);
            noms.push(e.raison_sociale.clone());
        }
    }
    noms
}

/// Prestataires à qui une première demande peut partir.
pub fn demandables(choix: &[PrestataireChoixDto]) -> Vec<PrestataireChoixDto> {
    choix
        .iter()
        .filter(|c| c.joignable && !c.demande_envoyee)
        .cloned()
        .collect()
}

pub fn controler_demande(choisis: &[Uuid]) -> Result<(), String> {
    match choisis.len() {
        0 => Err("Choisissez au moins un prestataire.".into()),
        1..=20 => Ok(()),
        _ => Err("Vingt prestataires au plus par envoi.".into()),
    }
}

pub fn libelle_statut_commande(s: &str) -> &'static str {
    match s {
        "a_envoyer" => "Bon de commande en attente d'envoi",
        "envoyee" => "Envoyée au prestataire",
        "a_confirmer" => "À confirmer par le prestataire",
        "confirmee" => "Confirmée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

/// Noter la confirmation du prestataire (et le conducteur).
pub fn peut_confirmer(etat: &str, a: &AchatsDto, c: &CommandeAchatDto) -> bool {
    a.peut_gerer
        && !matches!(etat, "close" | "refusee" | "annulee")
        && matches!(c.statut.as_str(), "envoyee" | "a_confirmer" | "confirmee")
}

pub fn peut_amender(etat: &str, a: &AchatsDto, c: &CommandeAchatDto) -> bool {
    a.peut_gerer
        && !matches!(
            etat,
            "close" | "refusee" | "annulee" | "en_cours" | "rentree"
        )
        && c.statut != "annulee"
}

/// Effectifs d'un avenant : bornes du serveur.
pub fn lire_effectifs(eleves: &str, adultes: &str) -> Result<(i32, i32), String> {
    let lire = |v: &str, max: i32, nom: &str| {
        v.trim()
            .parse::<i32>()
            .ok()
            .filter(|n| (0..=max).contains(n))
            .ok_or_else(|| format!("Nombre {nom} : entre 0 et {max}."))
    };
    Ok((
        lire(eleves, 2000, "d'élèves")?,
        lire(adultes, 500, "d'adultes")?,
    ))
}

#[derive(Clone, Debug, Default)]
pub struct SaisiePrestataire {
    pub raison_sociale: String,
    pub siren: String,
    pub telephone: String,
    pub categories: Vec<String>,
    pub email: String,
    pub actif: bool,
}

impl SaisiePrestataire {
    pub fn depuis(p: &PrestataireDto) -> Self {
        Self {
            raison_sociale: p.raison_sociale.clone(),
            siren: p.siren.clone().unwrap_or_default(),
            telephone: p.telephone.clone().unwrap_or_default(),
            categories: p.categories.clone(),
            email: String::new(),
            actif: p.actif,
        }
    }

    /// `version` : `None` à la création (l'adresse saisie accompagne alors la fiche).
    pub fn composer(&self, version: Option<i32>) -> Result<PrestataireSaisieDto, String> {
        let option = |v: &str| (!v.trim().is_empty()).then(|| v.trim().to_string());
        if self.raison_sociale.trim().is_empty() {
            return Err("La raison sociale est obligatoire.".into());
        }
        if self.categories.is_empty() {
            return Err("Choisissez au moins une catégorie.".into());
        }
        Ok(PrestataireSaisieDto {
            raison_sociale: self.raison_sociale.trim().to_string(),
            siren: option(&self.siren.replace(' ', "")),
            telephone: option(&self.telephone),
            categories: self.categories.clone(),
            adresses: match version {
                None => option(&self.email).into_iter().collect(),
                Some(_) => Vec::new(),
            },
            version,
            actif: version.map(|_| self.actif),
        })
    }
}

/// Filtre de l'annuaire sur le nom, les adresses actives et les catégories.
pub fn filtrer_annuaire(liste: &[PrestataireDto], q: &str) -> Vec<PrestataireDto> {
    let q = q.trim().to_lowercase();
    liste
        .iter()
        .filter(|p| {
            q.is_empty()
                || p.raison_sociale.to_lowercase().contains(&q)
                || libelle_categories(&p.categories)
                    .to_lowercase()
                    .contains(&q)
                || p.adresses
                    .iter()
                    .any(|a| a.desactivee_le.is_none() && a.email.contains(&q))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn devis(n: u128, statut: &str, montant: Option<i64>) -> DevisDto {
        DevisDto {
            id: id(n),
            prestataire_id: id(100 + n),
            raison_sociale: format!("Cars {n}"),
            origine: "manuel".into(),
            reference: None,
            montant_centimes: montant,
            montant_propose_centimes: None,
            valide_jusqu_au: None,
            perime: false,
            inclus: None,
            conditions_annulation: None,
            statut: statut.into(),
            rev: 1,
            document_id: None,
            cree_le: Utc::now(),
            empreinte: Some("a".repeat(64)),
        }
    }

    fn achats(devis: Vec<DevisDto>) -> AchatsDto {
        AchatsDto {
            sortie_id: id(1),
            peut_gerer: true,
            peut_signer: true,
            devis,
            envois: Vec::new(),
            commandes: Vec::new(),
        }
    }

    fn envoi(presta: u128, type_: &str, statut: &str) -> EnvoiDto {
        EnvoiDto {
            id: id(500),
            prestataire_id: id(presta),
            raison_sociale: format!("P{presta}"),
            type_: type_.into(),
            statut: statut.into(),
            objet: String::new(),
            tentatives: 1,
            envoye_le: None,
            cree_le: Utc::now(),
        }
    }

    #[test]
    fn la_signature_porte_sur_le_seul_devis_retenu_a_l_etape_et_avec_le_droit() {
        let mut a = achats(vec![
            devis(1, "recu", Some(100)),
            devis(2, "choisi", Some(200)),
        ]);
        assert_eq!(devis_a_signer("a_signer", &a).map(|d| d.id), Some(id(2)));
        assert!(devis_a_signer("preparation", &a).is_none());
        assert!(signature_bloquee("a_signer", &a).is_none());
        a.peut_signer = false;
        assert!(devis_a_signer("a_signer", &a).is_none());
        assert!(signature_bloquee("a_signer", &a).is_none());
        let sans = achats(vec![devis(1, "recu", Some(100))]);
        assert!(signature_bloquee("a_signer", &sans).is_some());
    }

    #[test]
    fn gestes_d_un_devis_selon_l_etape_et_l_etat() {
        let a = achats(vec![
            devis(1, "a_confirmer", None),
            devis(2, "recu", Some(1)),
        ]);
        let g = gestes_devis("preparation", &a, &a.devis[0]);
        assert!(g.confirmer_montant && g.ecarter && !g.choisir);
        assert!(gestes_devis("preparation", &a, &a.devis[1]).choisir);
        assert_eq!(
            gestes_devis("ouverte", &a, &a.devis[1]),
            GestesDevis::default()
        );
        let signe = achats(vec![devis(1, "signe", Some(1)), devis(2, "recu", Some(1))]);
        assert!(!gestes_devis("preparation", &signe, &signe.devis[1]).choisir);
    }

    #[test]
    fn la_relance_ne_vise_que_les_demandes_parties_sans_reponse() {
        let d = vec![devis(1, "recu", Some(1))]; // prestataire 101
        let e = vec![
            envoi(101, "demande_devis", "envoye"),
            envoi(102, "demande_devis", "envoye"),
            envoi(103, "demande_devis", "echec"),
            envoi(104, "demande_devis", "envoye"),
            envoi(104, "relance", "a_envoyer"),
        ];
        assert_eq!(a_relancer(&e, &d), vec!["P102".to_string()]);
    }

    #[test]
    fn avenant_confirmation_et_saisie_de_devis() {
        let mut a = achats(Vec::new());
        a.commandes.push(CommandeAchatDto {
            id: id(9),
            numero: 1,
            devis_id: id(1),
            prestataire_id: id(101),
            raison_sociale: "Cars".into(),
            statut: "envoyee".into(),
            montant_centimes: 1,
            effectif_eleves_commande: 1,
            effectif_adultes_commande: 1,
            debut_commande: Utc::now(),
            fin_commande: Utc::now(),
            confirmee_le: None,
            signe_le: Utc::now(),
            niveau_signature: "S1".into(),
            nb_avenants: 0,
            bon_pour_accord_id: None,
        });
        let c = a.commandes[0].clone();
        assert!(peut_confirmer("ouverte", &a, &c) && peut_amender("ouverte", &a, &c));
        assert!(!peut_amender("en_cours", &a, &c));
        assert!(!peut_confirmer("close", &a, &c));
        assert!(peut_saisir_devis("ouverte", &a));
        a.commandes[0].statut = "annulee".into();
        assert!(!peut_saisir_devis("ouverte", &a));
        assert!(lire_effectifs("52", "4").is_ok());
        assert!(lire_effectifs("-1", "4").is_err());
        assert!(lire_effectifs("52", "").is_err());
    }

    #[test]
    fn la_fiche_prestataire_exige_nom_et_categorie_et_ne_renvoie_l_adresse_qu_a_la_creation() {
        let mut s = SaisiePrestataire {
            raison_sociale: " Cars Martin ".into(),
            siren: "732 829 320".into(),
            email: "a@cars.fr".into(),
            actif: true,
            ..Default::default()
        };
        assert!(s.composer(None).is_err());
        s.categories.push("transporteur".into());
        let c = s.composer(None).unwrap();
        assert_eq!(c.raison_sociale, "Cars Martin");
        assert_eq!(c.siren.as_deref(), Some("732829320"));
        assert_eq!(c.adresses, vec!["a@cars.fr".to_string()]);
        assert_eq!(c.actif, None);
        let m = s.composer(Some(3)).unwrap();
        assert!(m.adresses.is_empty());
        assert_eq!((m.version, m.actif), (Some(3), Some(true)));
    }

    #[test]
    fn demandes_bornees_et_prestataires_joignables_seulement() {
        assert!(controler_demande(&[]).is_err());
        assert!(controler_demande(&[id(1)]).is_ok());
        assert!(controler_demande(&vec![id(1); 21]).is_err());
        let c = |joignable, demande_envoyee| PrestataireChoixDto {
            id: id(1),
            raison_sociale: "x".into(),
            categories: Vec::new(),
            joignable,
            demande_envoyee,
            devis_recu: false,
        };
        assert_eq!(
            demandables(&[c(true, false), c(false, false), c(true, true)]).len(),
            1
        );
    }
}
