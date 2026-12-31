//! Création d'un élève depuis la liste (`/web/eleves`). Le serveur valide l'identité, l'INE et le droit de gestion ; l'écran
//! prévient seulement d'un homonyme déjà présent avant de créer.

use ent_web_api::{FiltreListeEleves, NouvelEleve};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Dialogue, Niveau, Selection, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_navigate;

use crate::modules::eleves_gestion::modele::{date, options, REGIMES};
use crate::noyau::ecriture::message_echec;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Saisie brute du formulaire.
#[derive(Debug, Default, Clone)]
pub struct SaisieEleve {
    pub nom: String,
    pub prenom: String,
    pub ine: String,
    pub sexe: String,
    pub naissance: String,
    pub classe: String,
    pub regime: String,
    pub entree: String,
}

fn facultatif(v: &str) -> Option<String> {
    Some(v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Corps envoyé au serveur, ou le message à afficher.
pub fn composer(s: &SaisieEleve) -> Result<NouvelEleve, String> {
    let (nom, prenom) = (s.nom.trim(), s.prenom.trim());
    if nom.is_empty() || prenom.is_empty() {
        return Err("Le nom et le prénom sont obligatoires.".into());
    }
    let jour = |v: &str, quoi: &str| match v.trim() {
        "" => Ok::<_, String>(None),
        v => date(v, quoi).map(Some),
    };
    Ok(NouvelEleve {
        nom: nom.to_string(),
        prenom: prenom.to_string(),
        ine: facultatif(&s.ine),
        sexe: facultatif(&s.sexe),
        date_naissance: jour(&s.naissance, "la date de naissance")?,
        classe: facultatif(&s.classe),
        regime: facultatif(&s.regime),
        date_entree: jour(&s.entree, "la date d'entrée")?,
    })
}

/// Recherche d'homonyme, sans tenir compte de la casse. La liste montre le prénom d'usage : on compare donc le premier
/// prénom, et un diminutif (« Cam » pour « Camille », trois lettres au moins) suffit à avertir. Ce n'est qu'un avertissement.
pub fn est_homonyme(nom: &str, prenom: &str, autre_nom: &str, autre_prenom: &str) -> bool {
    let premier = |p: &str| {
        p.trim()
            .split([' ', ','])
            .next()
            .unwrap_or_default()
            .to_lowercase()
    };
    let (a, b) = (premier(prenom), premier(autre_prenom));
    let diminutif = |court: &str, long: &str| court.chars().count() >= 3 && long.starts_with(court);
    nom.trim().to_lowercase() == autre_nom.trim().to_lowercase()
        && (a == b || diminutif(&a, &b) || diminutif(&b, &a))
}

#[component]
pub fn DialogueNouvelEleve(ouvert: RwSignal<bool>) -> impl IntoView {
    let champs: [RwSignal<String>; 8] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let [nom, prenom, ine, sexe, naissance, classe, regime, entree] = champs;
    let erreur = RwSignal::new(None::<String>);
    let homonyme = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let classes = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client()
                    .classes(aujourdhui())
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            }
        }
    });
    // Une identité modifiée remet l'avertissement d'homonyme à zéro.
    Effect::new(move |_| {
        nom.track();
        prenom.track();
        homonyme.set(None);
    });
    let navigate = use_navigate();
    let creer = Callback::new(move |_| {
        if en_cours.get_untracked() {
            return;
        }
        let saisie = SaisieEleve {
            nom: nom.get_untracked(),
            prenom: prenom.get_untracked(),
            ine: ine.get_untracked(),
            sexe: sexe.get_untracked(),
            naissance: naissance.get_untracked(),
            classe: classe.get_untracked(),
            regime: regime.get_untracked(),
            entree: entree.get_untracked(),
        };
        let corps = match composer(&saisie) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        let confirme = homonyme.get_untracked().is_some();
        let navigate = navigate.clone();
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            if !confirme {
                let filtre = FiltreListeEleves {
                    q: format!("{} {}", corps.nom, corps.prenom),
                    limite: 20,
                    ..Default::default()
                };
                // Recherche indisponible : le serveur reste libre de refuser, on ne bloque pas.
                if let Ok(l) = session::client().eleves_liste(&filtre).await {
                    if let Some(e) = l
                        .eleves
                        .iter()
                        .find(|e| est_homonyme(&corps.nom, &corps.prenom, &e.nom, &e.prenom))
                    {
                        let ou = e.classe.clone().unwrap_or_else(|| "sans classe".into());
                        homonyme.set(Some(format!(
                            "{} {} existe déjà ({ou}). Vérifiez sa fiche avant de créer un second dossier.",
                            e.prenom, e.nom
                        )));
                        en_cours.set(false);
                        return;
                    }
                }
            }
            match session::client().creer_eleve(&corps).await {
                Ok(e) => {
                    ouvert.set(false);
                    champs.iter().for_each(|c| c.set(String::new()));
                    navigate(
                        &format!("/web/eleves/{}/dossier?nouveau=1", e.id),
                        Default::default(),
                    );
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    });
    view! {
        <Dialogue ouvert=ouvert titre="Ajouter un élève" id="dlg-eleve-nouveau">
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre="Non créé".to_string()>{m}</Alerte> })}
            {move || homonyme.get().map(|m| view! { <Alerte niveau=Niveau::Avertissement titre="Homonyme".to_string()>{m}</Alerte> })}
            <ChampTexte id="ne-nom" libelle="Nom" valeur=nom requis=true/>
            <ChampTexte id="ne-prenom" libelle="Prénom" valeur=prenom requis=true/>
            <ChampTexte id="ne-naissance" libelle="Date de naissance" valeur=naissance genre="date"/>
            <Selection id="ne-sexe" libelle="Sexe" valeur=sexe options=options("Non renseigné", &[("F", "Féminin"), ("M", "Masculin")])/>
            <ChampTexte id="ne-ine" libelle="INE (s'il est connu)" valeur=ine/>
            {move || {
                let mut o = vec![(String::new(), "Sans classe pour l'instant".to_string())];
                o.extend(classes.get().unwrap_or_default().into_iter().map(|c| (c.code.clone(), c.code)));
                view! { <Selection id="ne-classe" libelle="Classe" valeur=classe options=o/> }
            }}
            <Selection id="ne-regime" libelle="Régime" valeur=regime options=options("Non renseigné", &REGIMES)/>
            <ChampTexte id="ne-entree" libelle="Date d'entrée (aujourd'hui si vide)" valeur=entree genre="date"/>
            <div class="ra-actions">
                <Bouton on_click=creer desactive=en_cours>
                    {move || if homonyme.get().is_some() { "Créer quand même" } else { "Créer le dossier" }}
                </Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
            </div>
        </Dialogue>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composition_et_homonyme() {
        let mut s = SaisieEleve {
            nom: " Durand ".into(),
            prenom: "Léa".into(),
            ..Default::default()
        };
        let c = composer(&s).unwrap();
        assert_eq!(
            (c.nom.as_str(), c.classe, c.date_entree),
            ("Durand", None, None)
        );
        s.naissance = "31/02".into();
        assert!(composer(&s).is_err());
        s.naissance.clear();
        s.prenom = "  ".into();
        assert!(composer(&s).is_err());
        assert!(est_homonyme("DURAND", "léa", "Durand", "Léa"));
        assert!(!est_homonyme("Durand", "Léa", "Durand", "Léo"));
        assert!(est_homonyme("Essai", "Camille", "Essai", "Cam"));
        assert!(est_homonyme("Essai", "Camille", "Essai", "Camille, Claude"));
    }
}
