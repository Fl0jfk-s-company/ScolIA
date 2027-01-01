//! A6 — organismes tiers et leurs contacts (`/web/organismes`). Le serveur décide des droits.

use ent_types::organismes::{
    AjouterContactOrganismeBody, OrganismeDto, OrganismeSaisieBody, RattacherCompteBody,
};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const TYPES: [(&str, &str); 7] = [
    ("ase", "Aide sociale à l'enfance"),
    ("collectivite", "Collectivité"),
    ("employeur", "Employeur"),
    ("association", "Association"),
    ("mutuelle_assurance", "Mutuelle ou assurance"),
    ("etablissement_scolaire", "Établissement scolaire"),
    ("autre", "Autre"),
];

fn libelle_type(code: &str) -> &'static str {
    TYPES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Autre", |(_, l)| *l)
}

fn options_types() -> Vec<(String, String)> {
    TYPES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[component]
pub fn PageOrganismes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().organismes().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    let choisi = RwSignal::new(None::<Uuid>);
    view! {
        <Title text="Organismes"/>
        <EnTetePage
            surtitre="Dossier administratif".to_string()
            titre="Organismes".to_string()
            sous_titre="Services gardiens, collectivités, employeurs, mutuelles : leurs contacts et leur compte payeur.".to_string()
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des organismes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(d)) => {
                let selection = choisi.get().and_then(|id| d.organismes.iter().find(|o| o.id == id).cloned());
                let libres: Vec<(Uuid, String)> = d.comptes_libres.into_iter().map(|c| (c.id, c.libelle)).collect();
                view! {
                    <section class="classe-section" aria-label="Liste des organismes">
                        {d.organismes.is_empty().then(|| view! { <p>"Aucun organisme enregistré."</p> })}
                        <ul class="ui-liste">
                            {d.organismes.into_iter().map(|o| {
                                let id = o.id;
                                let detail = format!(
                                    "{}{}",
                                    libelle_type(&o.type_),
                                    if o.actif { "" } else { " · inactif" }
                                );
                                view! {
                                    <li class="ui-liste__element">
                                        <div class="ui-liste__principal">
                                            <span class="ui-liste__titre">{o.nom}</span>
                                            <span class="ui-liste__detail">{detail}</span>
                                        </div>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(id)))>
                                            "Ouvrir"
                                        </Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </section>
                    {selection.map(|o| view! { <Fiche organisme=o libres=libres recharger=recharger/> })}
                }.into_any()
            }
        }}
        <Formulaire organisme=None recharger=recharger/>
    }
}

#[component]
fn Formulaire(organisme: Option<OrganismeDto>, recharger: Callback<()>) -> impl IntoView {
    let id = organisme.as_ref().map(|o| o.id);
    let texte = |f: fn(&OrganismeDto) -> Option<String>| {
        RwSignal::new(organisme.as_ref().and_then(f).unwrap_or_default())
    };
    let type_ = RwSignal::new(
        organisme
            .as_ref()
            .map_or_else(|| "autre".to_string(), |o| o.type_.clone()),
    );
    let nom = texte(|o| Some(o.nom.clone()));
    let siret = texte(|o| o.siret.clone());
    let adresse = texte(|o| o.adresse.clone());
    let email = texte(|o| o.email.clone());
    let telephone = texte(|o| o.telephone.clone());
    let actif = RwSignal::new(organisme.as_ref().is_none_or(|o| o.actif));
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        if nom.get_untracked().trim().is_empty() {
            return erreur.set(Some("Indiquez le nom de l'organisme.".into()));
        }
        let facultatif =
            |s: RwSignal<String>| Some(s.get_untracked()).filter(|v| !v.trim().is_empty());
        let body = OrganismeSaisieBody {
            type_: type_.get_untracked(),
            nom: nom.get_untracked(),
            siret: facultatif(siret),
            adresse: facultatif(adresse),
            email: facultatif(email),
            telephone: facultatif(telephone),
            actif: actif.get_untracked(),
        };
        ecriture.lancer(async move {
            match id {
                Some(id) => session::client().modifier_organisme(id, &body).await?,
                None => session::client().creer_organisme(&body).await?,
            }
            Ok("Organisme enregistré.".to_string())
        });
    };
    let prefixe = id.map_or_else(|| "org-nouveau".to_string(), |i| format!("org-{i}"));
    view! {
        <section class="classe-section">
            <h2>{if id.is_some() { "Modifier l'organisme" } else { "Nouvel organisme" }}</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=enregistrer novalidate>
                <ChampTexte id=format!("{prefixe}-nom") libelle="Nom" valeur=nom requis=true autocomplete="off"/>
                <Selection id=format!("{prefixe}-type") libelle="Type" valeur=type_ options=options_types()/>
                <ChampTexte id=format!("{prefixe}-siret") libelle="SIRET (facultatif)" valeur=siret autocomplete="off"/>
                <ChampTexte id=format!("{prefixe}-adresse") libelle="Adresse" valeur=adresse autocomplete="off"/>
                <crate::noyau::adresse::SuggestionAdresse voie=adresse/>
                <ChampTexte id=format!("{prefixe}-email") libelle="E-mail" valeur=email genre="email" autocomplete="off"/>
                <ChampTexte id=format!("{prefixe}-tel") libelle="Téléphone" valeur=telephone autocomplete="off"/>
                <Case id=format!("{prefixe}-actif") libelle="Actif" coche=actif/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Fiche(
    organisme: OrganismeDto,
    libres: Vec<(Uuid, String)>,
    recharger: Callback<()>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = organisme.id;
    let ecriture = Ecriture::nouveau(recharger);
    let q = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let fonction = RwSignal::new(String::new());
    let compte = RwSignal::new(String::new());
    let trouvees = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().personnes_rechercher(q.trim()).await
        }
    });
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        recherche.set(q.get_untracked());
    };
    let rattacher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(compte_id) = compte.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez un compte.");
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .rattacher_compte_organisme(id, &RattacherCompteBody { compte_id })
                .await?;
            Ok("Compte rattaché.".to_string())
        });
    };
    let mut options_comptes = vec![(String::new(), "Choisir…".to_string())];
    options_comptes.extend(libres.iter().map(|(i, l)| (i.to_string(), l.clone())));
    let rattachable = organisme.comptes.is_empty() && !libres.is_empty();
    let comptes = organisme
        .comptes
        .iter()
        .map(|c| c.libelle.clone())
        .collect::<Vec<_>>()
        .join(", ");
    let contacts = organisme.contacts.clone();
    view! {
        <section class="classe-section">
            <h2>{organisme.nom.clone()}</h2>
            <RetourEcriture ecriture=ecriture/>
            {(!comptes.is_empty()).then(|| view! { <p>{format!("Compte payeur : {comptes}")}</p> })}
            <h3>"Contacts"</h3>
            {contacts.is_empty().then(|| view! { <p>"Aucun contact."</p> })}
            <ul class="ui-liste">
                {contacts.into_iter().map(|c| {
                    let contact = c.id;
                    let detail = [c.fonction, c.telephone, c.email].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                    view! {
                        <li class="ui-liste__element">
                            <div class="ui-liste__principal">
                                <span class="ui-liste__titre">{c.nom}</span>
                                <span class="ui-liste__detail">{detail}</span>
                            </div>
                            {move || moteur.get().a("personnes.gerer").then(|| view! {
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().clore_contact_organisme(contact).await?;
                                    Ok("Contact retiré.".to_string())
                                }))>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {move || moteur.get().a("personnes.gerer").then(|| view! {
                <form class="pile" on:submit=chercher novalidate>
                    <ChampTexte id="org-q" libelle="Ajouter un contact : chercher une personne" valeur=q autocomplete="off"/>
                    <ChampTexte id="org-fonction" libelle="Fonction (référent, gestionnaire…)" valeur=fonction autocomplete="off"/>
                    <Bouton variante=Variante::Secondaire soumettre=true>"Chercher"</Bouton>
                </form>
                <ul class="ui-liste">
                    {move || trouvees.get().and_then(Result::ok).unwrap_or_default().into_iter().map(|t| {
                        let personne_id = t.personne.id;
                        let nom = format!("{} {}", t.personne.prenom.unwrap_or_default(), t.personne.nom);
                        view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__titre">{nom}</span>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    let body = AjouterContactOrganismeBody {
                                        personne_id,
                                        fonction: Some(fonction.get_untracked()).filter(|f| !f.trim().is_empty()),
                                    };
                                    ecriture.lancer(async move {
                                        session::client().ajouter_contact_organisme(id, &body).await?;
                                        Ok("Contact ajouté.".to_string())
                                    });
                                })>"Ajouter"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {(rattachable).then(|| view! {
                <form class="pile" on:submit=rattacher novalidate>
                    <Selection id="org-compte" libelle="Rattacher un compte payeur existant" valeur=compte options=options_comptes/>
                    <Bouton variante=Variante::Secondaire soumettre=true>"Rattacher"</Bouton>
                </form>
            })}
        </section>
        <Formulaire organisme=Some(organisme) recharger=recharger/>
    }
}
