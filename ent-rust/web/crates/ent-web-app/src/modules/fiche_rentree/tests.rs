//! Rendu serveur de la fiche de rentrée : saisies gardées d'un rechargement à l'autre, clôture confirmée.

use super::*;
use ent_web_ui::fournir_notifications;

fn rendu<V: IntoView + 'static>(v: V) -> String {
    v.into_view().to_html()
}

fn section(code: &str, etat: &str, remarque: Option<&str>) -> SectionFicheDto {
    SectionFicheDto {
        section: code.into(),
        etat: etat.into(),
        remarque: remarque.map(str::to_string),
        repondue_le: None,
    }
}

fn fiche(sections: Vec<SectionFicheDto>) -> FicheRentreeDto {
    FicheRentreeDto {
        id: Uuid::from_u128(1),
        annee_scolaire: "2026-2027".into(),
        message: None,
        cloture_prevue_le: None,
        etat: "en_cours".into(),
        enfants: vec![],
        sections,
        envoyee_le: None,
    }
}

const NON_ENREGISTREE: &str = "pas encore enregistrée";

#[test]
fn enregistrer_une_section_garde_la_saisie_des_autres() {
    Owner::new().with(|| {
        fournir_notifications();
        let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
        let brouillons = Brouillons::nouveau();
        let id = Uuid::from_u128(1);
        let avant = fiche(vec![
            section("adresse", "a_faire", None),
            section("urgence", "a_faire", None),
        ]);
        let html = rendu(
            view! { <CarteFiche fiche=avant.clone() brouillons=brouillons ecriture=ecriture/> },
        );
        assert!(!html.contains(NON_ENREGISTREE), "{html}");
        // La famille écrit dans « urgence » sans l'enregistrer, puis enregistre « adresse ».
        let urgence = brouillons.saisie(id, &avant.sections[1]);
        urgence.choix.set("modifie".into());
        urgence.remarque.set("Nouveau numéro".into());
        let adresse = brouillons.saisie(id, &avant.sections[0]);
        adresse.choix.set("inchange".into());
        // La liste est rechargée : les cartes sont recréées avec la réponse du serveur.
        let apres = fiche(vec![
            section("adresse", "inchange", None),
            section("urgence", "a_faire", None),
        ]);
        let html = rendu(
            view! { <CarteFiche fiche=apres.clone() brouillons=brouillons ecriture=ecriture/> },
        );
        assert!(
            html.contains(&format!("remarque-{id}-urgence")),
            "le champ de la saisie en cours reste ouvert : {html}"
        );
        assert!(html.contains(NON_ENREGISTREE), "{html}");
        let gardee = brouillons.saisie(id, &apres.sections[1]);
        assert_eq!(gardee.remarque.get_untracked(), "Nouveau numéro");
        // Une fois la saisie enregistrée, plus rien n'est en attente.
        let fin = fiche(vec![
            section("adresse", "inchange", None),
            section("urgence", "modifie", Some("Nouveau numéro")),
        ]);
        let html = rendu(view! { <CarteFiche fiche=fin brouillons=brouillons ecriture=ecriture/> });
        assert!(!html.contains(NON_ENREGISTREE), "{html}");
    });
}

#[test]
fn section_non_touchee_suit_le_serveur() {
    Owner::new().with(|| {
        let brouillons = Brouillons::nouveau();
        let id = Uuid::from_u128(1);
        brouillons.saisie(id, &section("adresse", "inchange", None));
        // Un enfant s'ajoute : le serveur a remis la section à faire.
        let s = brouillons.saisie(id, &section("adresse", "a_faire", None));
        assert_eq!(s.choix.get_untracked(), "");
    });
}

fn campagne(statut: &str) -> CampagneFicheDto {
    CampagneFicheDto {
        id: Uuid::from_u128(2),
        annee_scolaire: "2026-2027".into(),
        statut: statut.into(),
        sections: vec!["adresse".into()],
        message: None,
        cloture_prevue_le: None,
        ouverte_le: Default::default(),
        close_le: None,
        nb_a_faire: 3,
        nb_en_cours: 2,
        nb_envoyees: 1,
        nb_traitees: 0,
        nb_dispensees: 0,
    }
}

#[test]
fn clore_une_campagne_demande_confirmation() {
    Owner::new().with(|| {
        fournir_notifications();
        let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
        let choisie = RwSignal::new(None);
        let html = rendu(
            view! { <LigneCampagne campagne=campagne("ouverte") choisie=choisie ecriture=ecriture/> },
        );
        assert!(html.contains("<dialog"), "{html}");
        assert!(html.contains("La clôture est définitive"), "{html}");
        assert!(html.contains("pas encore envoyées : 5"), "{html}");
        assert!(html.contains("Clore définitivement"), "{html}");
        let html = rendu(
            view! { <LigneCampagne campagne=campagne("close") choisie=choisie ecriture=ecriture/> },
        );
        assert!(!html.contains("<dialog"), "{html}");
    });
}
