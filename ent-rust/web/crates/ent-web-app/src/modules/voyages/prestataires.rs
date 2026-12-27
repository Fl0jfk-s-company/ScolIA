//! Annuaire des prestataires (transporteurs, hébergeurs…) et liens d'entrée. Seule source des
//! destinataires : une adresse n'y entre que saisie par une personne habilitée.

use ent_types::voyages_achats::PrestataireDto;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, LienBouton, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_achats::{
    filtrer_annuaire, libelle_categories, SaisiePrestataire, CATEGORIES_PRESTATAIRE,
};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

pub(super) fn chemin_annuaire() -> String {
    format!("{}/prestataires", navigation::VOYAGES)
}

pub(super) fn chemin_tri() -> String {
    format!("{}/courrier", navigation::VOYAGES)
}

/// Boutons de la liste des sorties, pour qui tient l'annuaire et la file de tri.
#[component]
pub fn LiensPrestataires() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        {move || moteur.get().a("voyages.prestataires").then(|| view! { <Liens/> })}
    }
}

#[component]
fn Liens() -> impl IntoView {
    let compte = LocalResource::new(|| async { session::client().courrier_a_trier_compte().await });
    view! {
        <LienBouton href=chemin_annuaire() variante=Variante::Secondaire>"Transporteurs et prestataires"</LienBouton>
        {move || {
            let n = compte.get().and_then(Result::ok).unwrap_or(0);
            let libelle = if n > 0 { format!("Courriers à trier ({n})") } else { "Courriers à trier".to_string() };
            view! { <LienBouton href=chemin_tri() variante=Variante::Secondaire>{libelle}</LienBouton> }
        }}
    }
}

#[component]
pub fn PagePrestataires() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Transporteurs et prestataires"/>
        <EnTetePage
            surtitre="Sorties et voyages".to_string()
            titre="Transporteurs et prestataires".to_string()
            sous_titre="Les demandes de devis et les commandes ne partent qu'aux adresses enregistrées ici.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'annuaire…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Annuaire/> }.into_any(),
        }}
    }
}

#[component]
fn Annuaire() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().prestataires().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let q = RwSignal::new(String::new());
    let nouveau = RwSignal::new(false);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="voy-barre">
            <Bouton on_click=Callback::new(move |_| nouveau.update(|o| *o = !*o))>"Nouveau prestataire"</Bouton>
            <LienBouton href=chemin_tri() variante=Variante::Secondaire>"Courriers à trier"</LienBouton>
            <LienBouton href=navigation::VOYAGES.to_string() variante=Variante::Discret>"Retour aux sorties"</LienBouton>
        </div>
        {move || nouveau.get().then(|| view! { <Formulaire existant=None ecriture=ecriture/> })}
        <ChampTexte id="voy-annuaire-q" libelle="Rechercher un nom, une adresse, une catégorie" valeur=q genre="search"/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'annuaire…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(v)) => {
                let v = StoredValue::new(v);
                view! {
                    {move || {
                        let filtres = v.with_value(|v| filtrer_annuaire(v, &q.get()));
                        if filtres.is_empty() {
                            view! { <p class="texte-attenue">"Aucun prestataire."</p> }.into_any()
                        } else {
                            view! {
                                <ul class="voy-liste">
                                    {filtres.into_iter().map(|p| view! { <Fiche p=p ecriture=ecriture/> }).collect_view()}
                                </ul>
                            }.into_any()
                        }
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Fiche(p: PrestataireDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let modifier = RwSignal::new(false);
    let email = RwSignal::new(String::new());
    let existant = StoredValue::new(p.clone());
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let e = email.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .prestataire_adresse_ajouter(id, e.trim())
                .await?;
            Ok("Adresse ajoutée.".to_string())
        });
    };
    let nom = p.raison_sociale.clone();
    view! {
        <li class="voy-carte">
            <div class="voy-carte__tete">
                <strong class="voy-carte__titre">{nom.clone()}</strong>
                {(!p.actif).then(|| view! { <Badge libelle="Inactif" ton=TonEtat::Avertissement/> })}
            </div>
            <p class="voy-carte__detail">{libelle_categories(&p.categories)}</p>
            {p.telephone.clone().map(|t| view! { <p class="voy-carte__detail">{format!("Téléphone : {t}")}</p> })}
            {p.siren.clone().map(|s| view! { <p class="voy-carte__detail">{format!("SIREN : {s}")}</p> })}
            <ul class="voy-liste voy-liste--simple">
                {p.adresses.iter().filter(|a| a.desactivee_le.is_none()).map(|a| {
                    let (aid, adresse): (Uuid, String) = (a.id, a.email.clone());
                    view! {
                        <li class="voy-ligne">
                            <span>{adresse.clone()}</span>
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                                libelle_accessible=format!("Désactiver l'adresse {adresse}")
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().prestataire_adresse_desactiver(id, aid).await?;
                                    Ok("Adresse désactivée.".to_string())
                                }))>"Désactiver"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <form class="voy-motif" on:submit=ajouter>
                <ChampTexte id=format!("voy-adresse-{id}") libelle=format!("Nouvelle adresse vérifiée de {nom}") valeur=email genre="email" requis=true/>
                <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Ajouter l'adresse"</Bouton>
            </form>
            <Bouton variante=Variante::Discret
                libelle_accessible=format!("Modifier la fiche de {nom}")
                on_click=Callback::new(move |_| modifier.update(|o| *o = !*o))>"Modifier la fiche"</Bouton>
            {move || modifier.get().then(|| view! { <Formulaire existant=Some(existant.get_value()) ecriture=ecriture/> })}
            <super::tiers_prestataire::FournisseurComptabilite pid=id nom=nom.clone()/>
        </li>
    }
}

/// Création (`existant` absent) ou modification d'une fiche, sur la version lue.
#[component]
fn Formulaire(existant: Option<PrestataireDto>, ecriture: Ecriture) -> impl IntoView {
    let cible = existant.as_ref().map(|p| (p.id, p.version));
    let depart = existant.as_ref().map_or_else(
        || SaisiePrestataire {
            categories: vec!["transporteur".into()],
            actif: true,
            ..Default::default()
        },
        SaisiePrestataire::depuis,
    );
    let prefixe = cible.map_or_else(
        || "voy-p-nouveau".to_string(),
        |(i, _)| format!("voy-p-{i}"),
    );
    let raison = RwSignal::new(depart.raison_sociale.clone());
    let siren = RwSignal::new(depart.siren.clone());
    let tel = RwSignal::new(depart.telephone.clone());
    let email = RwSignal::new(String::new());
    let actif = RwSignal::new(depart.actif);
    let categories: Vec<(&'static str, &'static str, RwSignal<bool>)> = CATEGORIES_PRESTATAIRE
        .iter()
        .map(|(c, l)| {
            (
                *c,
                *l,
                RwSignal::new(depart.categories.iter().any(|x| x == c)),
            )
        })
        .collect();
    let cases = categories
        .iter()
        .map(|(c, l, s)| view! { <Case id=format!("{prefixe}-{c}") libelle=*l coche=*s/> })
        .collect_view();
    let categories = StoredValue::new(categories);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = SaisiePrestataire {
            raison_sociale: raison.get_untracked(),
            siren: siren.get_untracked(),
            telephone: tel.get_untracked(),
            categories: categories.with_value(|v| {
                v.iter()
                    .filter(|(_, _, s)| s.get_untracked())
                    .map(|(c, _, _)| (*c).to_string())
                    .collect()
            }),
            email: email.get_untracked(),
            actif: actif.get_untracked(),
        };
        match saisie.composer(cible.map(|c| c.1)) {
            Err(m) => ecriture.erreur.set(Some(m)),
            Ok(dto) => ecriture.lancer(async move {
                match cible {
                    Some((id, _)) => session::client().prestataire_modifier(id, &dto).await?,
                    None => session::client().prestataire_creer(&dto).await?,
                };
                Ok("Fiche enregistrée.".to_string())
            }),
        }
    };
    view! {
        <form class="voy-motif" on:submit=envoyer>
            <ChampTexte id=format!("{prefixe}-nom") libelle="Raison sociale" valeur=raison requis=true/>
            <fieldset class="ui-champ"><legend class="ui-champ__libelle">"Catégories"</legend>{cases}</fieldset>
            <ChampTexte id=format!("{prefixe}-tel") libelle="Téléphone" valeur=tel genre="tel"/>
            <ChampTexte id=format!("{prefixe}-siren") libelle="SIREN" valeur=siren inputmode="numeric"/>
            {cible.is_none().then(|| view! { <ChampTexte id="voy-p-nouveau-email" libelle="Adresse électronique vérifiée" valeur=email genre="email"/> })}
            {cible.is_some().then(|| view! { <Case id=format!("{prefixe}-actif") libelle="Prestataire actif" coche=actif/> })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
        </form>
    }
}
