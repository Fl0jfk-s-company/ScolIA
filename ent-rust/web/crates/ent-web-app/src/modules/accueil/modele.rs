//! Logique de l'accueil (pure, testée en natif) : correspondances entre les vues du serveur
//! (`ent-types::portail`) et l'affichage. Aucune règle de droit ici : le serveur ne renvoie que
//! les tuiles permises.

use ent_web_api::types_portail::{Bandeau, GraviteBandeau, ModePortail, ProfilPortail, TonLigne};
use ent_web_ui::{Largeur, Niveau};

use crate::composants_metier::seances::Moment;

/// Largeur Bento proposée par le serveur (4, 6, 8, 12) ; toute autre valeur donne 12 colonnes.
pub fn largeur(colonnes: u8) -> Largeur {
    match colonnes {
        4 => Largeur::Quatre,
        6 => Largeur::Six,
        8 => Largeur::Huit,
        _ => Largeur::Douze,
    }
}

/// Classe CSS d'une ligne selon son ton (le sens reste porté par le libellé, pas seulement la couleur).
pub fn classe_ton(ton: TonLigne) -> &'static str {
    match ton {
        TonLigne::Neutre => "ui-liste__element",
        TonLigne::Attention => "ui-liste__element accueil-ligne--attention",
        TonLigne::Alerte => "ui-liste__element accueil-ligne--alerte",
    }
}

/// « 3 absences à justifier » → « absences à justifier » : le chiffre est affiché à part, en grand.
pub fn sans_nombre(principal: &str) -> String {
    let t = principal.trim_start();
    let reste = t
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start();
    if reste.len() < t.len() && !reste.is_empty() {
        reste.to_string()
    } else {
        t.to_string()
    }
}

/// Le professeur garde la tuile « Faire l'appel » de la séance en cours.
pub fn est_professeur(profil: ProfilPortail) -> bool {
    profil == ProfilPortail::Professeur
}

/// Avancement d'une séance du jour, pour la tuile « Appels du jour ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvancementAppel {
    Fait,
    EnCours,
    /// Séance finie dont l'appel manque.
    AFaire,
    AVenir,
}

impl AvancementAppel {
    pub fn de(m: Moment, fait: bool) -> AvancementAppel {
        match (fait, m) {
            (true, _) => AvancementAppel::Fait,
            (false, Moment::EnCours) => AvancementAppel::EnCours,
            (false, Moment::Terminee) => AvancementAppel::AFaire,
            (false, Moment::DansMinutes(_)) => AvancementAppel::AVenir,
        }
    }

    pub fn classe(self) -> &'static str {
        match self {
            AvancementAppel::Fait => "fait",
            AvancementAppel::EnCours => "en-cours",
            AvancementAppel::AFaire => "a-faire",
            AvancementAppel::AVenir => "a-venir",
        }
    }
}

/// Légende non vide de la tuile : « 2 faits », « 1 en cours »… (le sens ne dépend pas de la couleur).
pub fn legende_appels(etats: &[AvancementAppel]) -> Vec<(&'static str, String)> {
    use AvancementAppel::*;
    [
        (Fait, "fait", "faits"),
        (EnCours, "en cours", "en cours"),
        (AFaire, "à faire", "à faire"),
        (AVenir, "à venir", "à venir"),
    ]
    .into_iter()
    .filter_map(|(e, un, plusieurs)| {
        let n = etats.iter().filter(|x| **x == e).count();
        (n > 0).then(|| {
            (
                e.classe(),
                format!("{n} {}", if n > 1 { plusieurs } else { un }),
            )
        })
    })
    .collect()
}

/// Début du titre d'un bandeau : la gravité est dite en toutes lettres, jamais portée par la seule couleur.
pub fn prefixe_gravite(g: GraviteBandeau) -> &'static str {
    match g {
        GraviteBandeau::Info => "Information",
        GraviteBandeau::Attention => "Attention",
        GraviteBandeau::Securite => "Sécurité",
    }
}

/// Niveau visuel d'un bandeau (la sécurité est annoncée comme une alerte).
pub fn niveau_bandeau(g: GraviteBandeau) -> Niveau {
    match g {
        GraviteBandeau::Info => Niveau::Info,
        GraviteBandeau::Attention => Niveau::Avertissement,
        GraviteBandeau::Securite => Niveau::Erreur,
    }
}

/// Bandeaux visibles une fois ceux que la personne a masqués retirés. Un bandeau non masquable (la sécurité,
/// R-PO15) reste toujours visible, même si son code figure parmi les masqués. Le masquage vit dans la page
/// (aucun stockage) : au prochain chargement, tout revient.
pub fn sans_masques(bandeaux: &[Bandeau], masques: &[String]) -> Vec<Bandeau> {
    bandeaux
        .iter()
        .filter(|b| !b.masquable || !masques.contains(&b.code))
        .cloned()
        .collect()
}

/// Phrase sous le titre selon le mode du moment (le serveur le calcule ; l'écran le dit).
pub fn sous_titre(mode: ModePortail) -> &'static str {
    match mode {
        ModePortail::JourneeModifiee => "Votre journée est modifiée aujourd'hui.",
        ModePortail::Vacances => "C'est les vacances.",
        ModePortail::Rentree => "C'est la rentrée.",
        ModePortail::Examens => "Période d'examens.",
        _ => "Voici votre journée.",
    }
}

/// Bouton qui passe de l'affichage détaillé à l'affichage discret, et retour.
pub fn bouton_discret(discret: bool) -> &'static str {
    if discret {
        "Afficher le détail"
    } else {
        "Masquer le détail"
    }
}

/// Élèves signalés manquants que la personne vient de décocher : elle les a retrouvés.
pub fn retrouves(cherches: &[uuid::Uuid], manquants: &[uuid::Uuid]) -> Vec<uuid::Uuid> {
    cherches
        .iter()
        .filter(|c| !manquants.contains(c))
        .copied()
        .collect()
}

pub fn bouton_securite(total: usize, manquants: usize) -> String {
    match (total.saturating_sub(manquants), manquants) {
        (0, _) => "Je n'ai aucun de ces élèves avec moi".into(),
        (1, 0) => "Je suis en sécurité avec cet élève".into(),
        (n, 0) => format!("Je suis en sécurité avec les {n} élèves"),
        (n, m) => format!("Je suis en sécurité avec {n} élève(s), il en manque {m}"),
    }
}

pub fn phrase_en_securite(surs: i64, manquants: i64) -> String {
    if manquants == 0 {
        format!("La direction sait que vos {surs} élèves sont en sécurité.")
    } else {
        format!(
            "La direction sait que {surs} élève(s) sont en sécurité et que {manquants} manque(nt)."
        )
    }
}

/// Réservations de salle du jour non terminées : (salle, horaire et objet), « En cours » en tête de détail.
pub fn salles_du_jour(
    reservations: &[ent_types::agenda::ReservationVue],
    jour: chrono::NaiveDate,
    maintenant: chrono::NaiveTime,
) -> Vec<(String, String)> {
    let mut l: Vec<_> = reservations
        .iter()
        .filter(|r| {
            r.jour == jour
                && r.heure_fin > maintenant
                && matches!(r.statut.as_str(), "demandee" | "confirmee")
        })
        .collect();
    l.sort_by_key(|r| r.heure_debut);
    l.into_iter()
        .map(|r| {
            let etat = if r.statut == "demandee" {
                " · à valider"
            } else if r.heure_debut <= maintenant {
                " · en cours"
            } else {
                ""
            };
            (
                r.salle_libelle.clone(),
                format!(
                    "{}–{} · {}{etat}",
                    r.heure_debut.format("%H:%M"),
                    r.heure_fin.format("%H:%M"),
                    r.intitule
                ),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(code: &str, g: GraviteBandeau, masquable: bool) -> Bandeau {
        Bandeau::nouveau(code, g, "texte", masquable, None)
    }

    #[test]
    fn un_eleve_cherche_le_reste_tant_qu_il_n_est_pas_decoche() {
        let (a, b) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
        assert!(retrouves(&[a, b], &[a, b]).is_empty());
        assert_eq!(retrouves(&[a, b], &[a]), vec![b]);
        assert!(retrouves(&[], &[a]).is_empty());
    }

    #[test]
    fn la_securite_ne_se_masque_pas_et_le_reste_oui() {
        let tous = vec![
            b("alerte.ppms", GraviteBandeau::Securite, false),
            b("structure.fermeture", GraviteBandeau::Attention, true),
        ];
        let masques = vec!["alerte.ppms".to_string(), "structure.fermeture".to_string()];
        let v = sans_masques(&tous, &masques);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].code, "alerte.ppms");
        assert_eq!(sans_masques(&tous, &[]).len(), 2);
    }

    #[test]
    fn le_pointage_dit_combien_et_qui_manque() {
        assert_eq!(
            bouton_securite(24, 0),
            "Je suis en sécurité avec les 24 élèves"
        );
        assert!(bouton_securite(24, 2).contains("22 élève(s), il en manque 2"));
        assert_eq!(
            bouton_securite(2, 2),
            "Je n'ai aucun de ces élèves avec moi"
        );
        assert!(phrase_en_securite(24, 0).contains("vos 24 élèves"));
    }

    #[test]
    fn la_gravite_est_dite_en_toutes_lettres() {
        assert_eq!(prefixe_gravite(GraviteBandeau::Securite), "Sécurité");
        assert_eq!(niveau_bandeau(GraviteBandeau::Securite), Niveau::Erreur);
        assert_eq!(niveau_bandeau(GraviteBandeau::Info), Niveau::Info);
        assert_eq!(sous_titre(ModePortail::Ordinaire), "Voici votre journée.");
        assert_eq!(sous_titre(ModePortail::Vacances), "C'est les vacances.");
    }

    #[test]
    fn largeur_connue_ou_pleine() {
        assert!(matches!(largeur(4), Largeur::Quatre));
        assert!(matches!(largeur(8), Largeur::Huit));
        assert!(matches!(largeur(7), Largeur::Douze));
    }

    #[test]
    fn le_chiffre_est_retire_du_libelle() {
        assert_eq!(
            sans_nombre("3 absences à justifier"),
            "absences à justifier"
        );
        assert_eq!(sans_nombre("Aucun message"), "Aucun message");
        assert_eq!(sans_nombre("12"), "12");
    }

    #[test]
    fn seul_le_professeur_a_le_bloc_appel() {
        assert!(est_professeur(ProfilPortail::Professeur));
        assert!(!est_professeur(ProfilPortail::Famille));
    }

    #[test]
    fn mes_salles_du_jour() {
        let h = |h| chrono::NaiveTime::from_hms_opt(h, 0, 0).unwrap();
        let jour = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let r = |debut, statut: &str| ent_types::agenda::ReservationVue {
            id: Default::default(),
            salle_id: Default::default(),
            salle_libelle: "B12".into(),
            jour,
            heure_debut: h(debut),
            heure_fin: h(debut + 1),
            intitule: "Atelier".into(),
            motif_categorie: "autre".into(),
            demandeur_nom: None,
            pour_nom: None,
            statut: statut.into(),
            effectif: None,
            mise_en_place: None,
            commentaire: None,
            je_suis_demandeur: true,
            serie_id: None,
            motif_decision: None,
            matiere: None,
            classe: None,
            pour_user_id: None,
            modifiable: true,
            concerne: true,
        };
        let l = salles_du_jour(
            &[
                r(16, "confirmee"),
                r(8, "confirmee"),
                r(14, "confirmee"),
                r(17, "refusee"),
            ],
            jour,
            chrono::NaiveTime::from_hms_opt(14, 30, 0).unwrap(),
        );
        assert_eq!(l.len(), 2, "{l:?}");
        assert!(l[0].1.ends_with("en cours"));
        assert!(!l[1].1.contains("en cours"));
    }

    #[test]
    fn appels_du_jour_etats_et_legende() {
        use AvancementAppel::*;
        let etats = [
            AvancementAppel::de(Moment::Terminee, true),
            AvancementAppel::de(Moment::Terminee, true),
            AvancementAppel::de(Moment::EnCours, false),
            AvancementAppel::de(Moment::Terminee, false),
            AvancementAppel::de(Moment::DansMinutes(5), false),
        ];
        assert_eq!(etats, [Fait, Fait, EnCours, AFaire, AVenir]);
        let textes: Vec<String> = legende_appels(&etats).into_iter().map(|(_, t)| t).collect();
        assert_eq!(textes, ["2 faits", "1 en cours", "1 à faire", "1 à venir"]);
        assert!(legende_appels(&[]).is_empty());
    }
}
