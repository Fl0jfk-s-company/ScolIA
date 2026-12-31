//! `/web/edt/localiser` (socle 10, lot T4) : « où est cet élève », présence d'un personnel, élèves sans cours
//! (permanence), relevé des lectures et écran du hall. Le serveur décide des droits de chaque bloc ; un bloc refusé
//! ne s'affiche pas. Aussi la page publique `/web/affichage-hall?jeton=…`.

pub mod modele;

mod hall;

pub use hall::PageEcranHall;

use chrono::NaiveDate;
use ent_types::edt_t4::EleveSansCoursDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::*;

#[component]
pub fn PageLocaliser() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Où est… ?"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Où est… ?".to_string()
            sous_titre="D'après l'emploi du temps : un élève, un personnel, et qui attend en permanence.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! {
                <OuEstEleve/>
                <PersonnelDisponible/>
                <SansCours/>
                <Releve/>
                <hall::ReglageHall/>
            }.into_any(),
        }}
    }
}

#[component]
fn OuEstEleve() -> impl IntoView {
    let usage = RwSignal::new("recherche".to_string());
    let reponse = RwSignal::new(None::<String>);
    let choisir = Callback::new(move |(id, nom): (uuid::Uuid, String)| {
        let u = usage.get_untracked();
        reponse.set(Some("Recherche…".to_string()));
        spawn_local(async move {
            let texte = match session::client().maintenant_eleve(id, &u).await {
                Ok(m) => format!("{nom} : {}", phrase_maintenant(&m)),
                Err(e) => message_echec(e),
            };
            reponse.set(Some(texte));
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="loc-eleve">
            <h2 id="loc-eleve">"Où est un élève maintenant ?"</h2>
            <p class="texte-attenue">"Chaque recherche est notée (qui, quel élève, pour quoi)."</p>
            <Selection id="loc-usage" libelle="Pour quoi" valeur=usage options=usages()/>
            <RechercheEleve id="loc-q" libelle="Nom de l'élève" action="Localiser" on_choisir=choisir/>
            {move || reponse.get().map(|t| view! { <p role="status"><strong>{t}</strong></p> })}
        </section>
    }
}

#[component]
fn PersonnelDisponible() -> impl IntoView {
    let reponse = RwSignal::new(None::<String>);
    let choisir = Callback::new(move |(user, nom): (uuid::Uuid, String)| {
        spawn_local(async move {
            let texte = match session::client().maintenant_personnel(user).await {
                Ok(p) => format!("{nom} : {}", phrase_presence(p.present)),
                Err(e) => message_echec(e),
            };
            reponse.set(Some(texte));
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="loc-pers">
            <h2 id="loc-pers">"Un personnel est-il disponible ?"</h2>
            <RecherchePersonnel id="loc-p" libelle="Nom du personnel" on_choisir=choisir/>
            {move || reponse.get().map(|t| view! { <p role="status"><strong>{t}</strong></p> })}
        </section>
    }
}

#[component]
fn SansCours() -> impl IntoView {
    let jour = RwSignal::new(String::new());
    Effect::new(move |_| jour.set(aujourdhui().to_string()));
    let liste = LocalResource::new(move || {
        let j = NaiveDate::parse_from_str(&jour.get(), "%Y-%m-%d").ok();
        async move {
            match j {
                Some(j) => session::client().eleves_sans_cours(j, None).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="classe-section" aria-labelledby="loc-perm">
            <h2 id="loc-perm">"Élèves sans cours (permanence)"</h2>
            <ChampTexte id="loc-jour" libelle="Jour" genre="date" valeur=jour/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <p class="texte-attenue">"Réservé à la direction, au secrétariat et à la vie scolaire."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(l))) => view! { <Plages eleves=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Plages(eleves: Vec<EleveSansCoursDto>) -> impl IntoView {
    if eleves.is_empty() {
        return view! { <EtatVide titre="Personne" message="Aucun élève sans cours ce jour-là."/> }
            .into_any();
    }
    plages(&eleves)
        .into_iter()
        .map(|(titre, noms)| {
            view! {
                <h3>{titre}</h3>
                <ul class="ui-liste">
                    {noms.into_iter().map(|n| view! { <li class="ui-liste__element">{n}</li> }).collect_view()}
                </ul>
            }
        })
        .collect_view()
        .into_any()
}

#[component]
fn Releve() -> impl IntoView {
    let releve = LocalResource::new(|| async {
        let au = aujourdhui();
        session::client()
            .releve_localisation(au - chrono::Duration::days(30), au)
            .await
    });
    view! {
        {move || match releve.get() {
            Some(Ok(l)) => view! {
                <section class="classe-section" aria-labelledby="loc-releve">
                    <h2 id="loc-releve">"Lectures à regarder (30 derniers jours)"</h2>
                    <p class="texte-attenue">"Un même élève cherché trois fois ou plus par la même personne, ou une réponse refusée."</p>
                    {l.is_empty().then(|| view! { <EtatVide titre="Rien à signaler" message="Aucune lecture inhabituelle."/> })}
                    <ul class="ui-liste">
                        {l.iter().map(|r| view! { <li class="ui-liste__element">{ligne_releve(r)}</li> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            // Refusé (hors direction et CPE) ou indisponible : le bloc ne s'affiche pas.
            _ => ().into_any(),
        }}
    }
}

/// Ferme une écriture de l'écran : réutilisé par le réglage du hall.
fn bouton_revoquer(ecriture: Ecriture, id: uuid::Uuid, libelle: String) -> impl IntoView {
    view! {
        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours libelle_accessible=format!("Couper l'écran {libelle}") on_click=Callback::new(move |_| {
            ecriture.lancer(async move {
                session::client().revoquer_affichage_hall(id).await?;
                Ok("Écran coupé : le lien ne fonctionne plus.".to_string())
            });
        })>"Couper"</Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}
