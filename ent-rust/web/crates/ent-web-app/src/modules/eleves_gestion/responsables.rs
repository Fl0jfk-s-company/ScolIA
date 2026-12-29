//! Coordonnées d'un responsable et adresse de son foyer, corrigées par le secrétariat. L'ancienne
//! valeur reste à l'historique.

use ent_types::dossier::{
    CoordonneeBody, CoordonneeDto, CoordonneeRemplacementBody, CoordonneeRetraitBody,
    ResponsableDto,
};
use ent_types::dossier_foyers::{AdresseFoyerBody, AdresseSaisie};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::adresse::SuggestionAdresse;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Responsables(eleve: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().fiche_dossier(eleve).await });
    view! {
        <section class="classe-section" aria-labelledby="g-responsables">
            <h2 id="g-responsables">"Coordonnées des responsables"</h2>
            {move || match fiche.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des responsables…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/>
                }.into_any(),
                Some(Ok(f)) if f.responsables.is_empty() => view! {
                    <p class="texte-attenue">"Aucun responsable lié. Ajoutez-en un depuis le dossier de l'élève."</p>
                }.into_any(),
                Some(Ok(f)) => view! {
                    {f.responsables.into_iter().map(|r| view! { <UnResponsable r=r/> }).collect_view()}
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn UnResponsable(r: ResponsableDto) -> impl IntoView {
    let nom = format!(
        "{} {}",
        r.personne.prenom.clone().unwrap_or_default(),
        r.personne.nom
    )
    .trim()
    .to_string();
    let ouvert = RwSignal::new(false);
    let (personne, foyer) = (r.personne.id, r.foyer_id);
    let libelle = format!("Modifier les coordonnées de {nom}");
    view! {
        <article class="pile">
            <h3>{format!("{nom} ({})", r.lien)}</h3>
            <Bouton variante=Variante::Secondaire libelle_accessible=libelle
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                {move || if ouvert.get() { "Fermer" } else { "Modifier les coordonnées" }}
            </Bouton>
            {move || ouvert.get().then(|| view! {
                <Coordonnees personne=personne/>
                {foyer.map(|f| view! { <Adresse foyer=f/> })}
            })}
        </article>
    }
}

fn libelle_type(t: &str) -> &str {
    match t {
        "email" => "E-mail",
        "mobile" => "Portable",
        "fixe" | "telephone" => "Téléphone",
        autre => autre,
    }
}

#[component]
fn Coordonnees(personne: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().coordonnees_personne(personne).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let genre = RwSignal::new("mobile".to_string());
    let valeur = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let v = valeur.get_untracked().trim().to_string();
        if v.is_empty() {
            return erreur.set(Some("Saisissez la nouvelle coordonnée.".into()));
        }
        let body = CoordonneeBody {
            type_: genre.get_untracked(),
            valeur: v,
            libelle: None,
            usages: vec!["notifications".into()],
            principal: true,
            raison: None,
            motif: None,
        };
        ecriture.lancer(async move {
            session::client()
                .ajouter_coordonnee_personne(personne, &body)
                .await?;
            valeur.set(String::new());
            Ok("Coordonnée ajoutée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des coordonnées…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.coordonnees.into_iter().filter(|c| c.au.is_none()).map(|c| view! {
                        <Ligne personne=personne c=c ecriture=ecriture/>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <form class="pile" on:submit=ajouter novalidate>
            <Selection id=format!("co-type-{personne}") libelle="Ajouter" valeur=genre options=vec![
                ("mobile".to_string(), "Portable".to_string()),
                ("email".to_string(), "E-mail".to_string()),
                ("fixe".to_string(), "Téléphone fixe".to_string()),
            ]/>
            <ChampTexte id=format!("co-valeur-{personne}") libelle="Numéro ou adresse e-mail" valeur=valeur autocomplete="off"/>
            <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Ajouter"</Bouton>
        </form>
    }
}

#[component]
fn Ligne(personne: Uuid, c: CoordonneeDto, ecriture: Ecriture) -> impl IntoView {
    let cid = c.id;
    let nature = libelle_type(&c.type_).to_string();
    let nouvelle = RwSignal::new(c.valeur.clone());
    let ancienne = c.valeur.clone();
    let remplacer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let v = nouvelle.get_untracked().trim().to_string();
        if v.is_empty() || v == ancienne {
            return;
        }
        let body = CoordonneeRemplacementBody {
            valeur: v,
            nature: None,
            raison: None,
            motif: None,
        };
        ecriture.lancer(async move {
            session::client()
                .remplacer_coordonnee_personne(personne, cid, &body)
                .await?;
            Ok("Coordonnée remplacée.".to_string())
        });
    };
    let retirer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .retirer_coordonnee_personne(personne, cid, &CoordonneeRetraitBody::default())
                .await?;
            Ok("Coordonnée retirée.".to_string())
        });
    };
    let retrait = format!("Retirer {nature} {}", c.valeur);
    view! {
        <li class="ui-liste__element">
            <form class="ui-liste__principal" on:submit=remplacer novalidate>
                <ChampTexte id=format!("co-{cid}") libelle=nature valeur=nouvelle autocomplete="off"/>
                <Bouton variante=Variante::Secondaire soumettre=true
                    en_cours=Signal::derive(move || ecriture.en_cours.get())>"Remplacer"</Bouton>
            </form>
            <Bouton variante=Variante::Discret libelle_accessible=retrait
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(retirer)>"Retirer"</Bouton>
        </li>
    }
}

#[component]
fn Adresse(foyer: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lu = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().foyer(foyer).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let champ = || RwSignal::new(String::new());
    let (voie, complement, code, commune) = (champ(), champ(), champ(), champ());
    // (code INSEE, nom) de la proposition choisie : le code n'est envoyé que si la commune n'a pas changé depuis.
    let cog = RwSignal::new((String::new(), String::new()));
    let demenagement = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    // Membres dont l'adresse de courrier suit un déménagement : cochés sauf adresse à eux.
    let membres = RwSignal::new(Vec::<(Uuid, String, RwSignal<bool>)>::new());
    Effect::new(move |_| {
        if let Some(Ok(f)) = lu.get() {
            membres.set(
                f.membres
                    .iter()
                    .map(|m| {
                        let nom = format!("{} {}", m.prenom.clone().unwrap_or_default(), m.nom);
                        (
                            m.personne_id,
                            nom.trim().to_string(),
                            RwSignal::new(!m.adresse_differente),
                        )
                    })
                    .collect(),
            );
        }
    });
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let texte = |s: RwSignal<String>| {
            let v = s.get_untracked().trim().to_string();
            (!v.is_empty()).then_some(v)
        };
        if texte(voie).is_none() || texte(code).is_none() || texte(commune).is_none() {
            return erreur.set(Some(
                "Indiquez la voie, le code postal et la commune.".into(),
            ));
        }
        let body = AdresseFoyerBody {
            adresse: AdresseSaisie {
                voie: texte(voie),
                complement_1: texte(complement),
                code_postal: texte(code),
                commune_libelle: texte(commune),
                commune_cog: {
                    let (insee, nom) = cog.get_untracked();
                    (!insee.is_empty() && texte(commune).as_deref() == Some(nom.as_str()))
                        .then_some(insee)
                },
                ..Default::default()
            },
            usage: None,
            date_effet: None,
            personnes: demenagement.get_untracked().then(|| {
                membres
                    .get_untracked()
                    .iter()
                    .filter(|(_, _, coche)| coche.get_untracked())
                    .map(|(id, _, _)| *id)
                    .collect()
            }),
        };
        let demenage = demenagement.get_untracked();
        ecriture.lancer(async move {
            let effet = session::client()
                .changer_adresse_foyer(foyer, &body, demenage)
                .await?;
            Ok(if effet.fiches_mises_a_jour > 0 {
                format!(
                    "Adresse enregistrée et reportée sur {} fiche(s).",
                    effet.fiches_mises_a_jour
                )
            } else {
                format!(
                    "Adresse enregistrée ({} membre(s) du foyer).",
                    effet.membres
                )
            })
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p class="texte-attenue">{move || match lu.get() {
            Some(Ok(f)) if f.adresses_masquees => "L'adresse de ce foyer ne vous est pas ouverte.".to_string(),
            Some(Ok(f)) => f.adresses.first()
                .map(|a| format!("Adresse actuelle : {}", a.adresse.normalisee))
                .unwrap_or_else(|| "Aucune adresse enregistrée.".to_string()),
            Some(Err(_)) => "L'adresse n'a pas pu être lue.".to_string(),
            None => "Chargement de l'adresse…".to_string(),
        }}</p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <form class="pile" on:submit=enregistrer novalidate>
            <ChampTexte id=format!("ad-voie-{foyer}") libelle="Numéro et voie" valeur=voie autocomplete="off"/>
            <SuggestionAdresse voie=voie code=code commune=commune cog=cog/>
            <ChampTexte id=format!("ad-complement-{foyer}") libelle="Complément" valeur=complement autocomplete="off"/>
            <ChampTexte id=format!("ad-code-{foyer}") libelle="Code postal" valeur=code inputmode="numeric" autocomplete="off"/>
            <ChampTexte id=format!("ad-commune-{foyer}") libelle="Commune" valeur=commune autocomplete="off"/>
            <Case id=format!("ad-demenage-{foyer}") libelle="Il s'agit d'un déménagement (et non d'une faute à corriger)" coche=demenagement/>
            {move || demenagement.get().then(|| view! {
                <fieldset class="pile">
                    <legend>"Reporter la nouvelle adresse sur la fiche de"</legend>
                    {membres.get().into_iter().map(|(id, nom, coche)| view! {
                        <Case id=format!("ad-suit-{foyer}-{id}") libelle=nom coche=coche/>
                    }).collect_view()}
                </fieldset>
            })}
            <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer l'adresse"</Bouton>
        </form>
    }
}
