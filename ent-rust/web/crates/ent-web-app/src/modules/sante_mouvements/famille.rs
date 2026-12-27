//! **Famille et remise** (socle 34, lot S2b) : appeler, demander un rappel, informer sans motif, remettre l'élève à
//! une personne autorisée, consigner une présentation refusée. Aucune règle d'autorisation ici : le serveur juge.

use ent_web_api::{FamilleRemise, Joignable, RemiseSaisie};
use ent_web_ui::{Badge, Bouton, Case, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    libelle_de, options_de, resume_joignable, MODES_REMISE, PREUVES, RESULTATS_APPEL,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

/// La fiche ouverte vit au niveau de la page : la file est relue après chaque écriture, la ligne est
/// recréée et un état local refermerait la fiche au milieu d'un appel.
#[derive(Clone, Copy)]
pub struct FicheOuverte(pub RwSignal<Option<Uuid>>);

#[component]
pub fn FamilleEtRemise(mouvement: Uuid, ecriture: Ecriture) -> impl IntoView {
    let FicheOuverte(fiche) = expect_context();
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            fiche.update(|f| *f = (*f != Some(mouvement)).then_some(mouvement));
        })>"Famille et remise"</Bouton>
        {move || (fiche.get() == Some(mouvement)).then(|| view! { <Panneau mouvement=mouvement ecriture=ecriture/> })}
    }
}

#[component]
fn Panneau(mouvement: Uuid, ecriture: Ecriture) -> impl IntoView {
    let vue = LocalResource::new(move || {
        // Toute écriture de la page relit la fiche (les appels et la remise changent).
        let _ = ecriture.en_cours.get();
        async move { session::client().sante_famille_remise(mouvement).await }
    });
    view! {
        {move || match vue.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la fiche famille…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            Some(Ok(f)) => view! { <Fiche mouvement=mouvement f=f ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Fiche(mouvement: Uuid, f: FamilleRemise, ecriture: Ecriture) -> impl IntoView {
    let accord = RwSignal::new(false);
    let interdites = f
        .interdites
        .iter()
        .map(|p| p.nom.clone())
        .collect::<Vec<_>>()
        .join(", ");
    let noms: Vec<(Uuid, String)> = f
        .joignables
        .iter()
        .map(|j| (j.personne_id, j.nom.clone()))
        .collect();
    let remise = f.remise.as_ref().map(|r| {
        format!(
            "Élève remis ({}) le {}",
            libelle_de(&MODES_REMISE, &r.mode),
            date_heure_paris(r.remis_le)
        )
    });
    let deja_remis = remise.is_some();
    view! {
        <div class="smv-formulaire">
            {f.consigne.clone().map(|c| view! { <p class="smv-erreur" role="alert">{c}</p> })}
            {(!interdites.is_empty()).then(|| view! { <p class="smv-erreur">{format!("Ne pas remettre à : {interdites}")}</p> })}
            {(f.remise.is_none()).then(|| f.interdites.clone().into_iter().map(|p| view! {
                <Refuser mouvement=mouvement personne=Some(p.personne_id) cause="interdite" libelle=format!("{} se présente : refuser", p.nom) ecriture=ecriture/>
            }).collect_view())}
            {f.interdiction_non_nominative.then(|| view! { <p class="smv-erreur">"Interdiction sans personne désignée : aucune remise accompagnée sans la direction."</p> })}
            {f.confidentiel.then(|| view! { <Badge libelle="Passage confidentiel : la famille n'est pas prévenue" ton=TonEtat::Avertissement/> })}
            {f.interne_ce_soir.then(|| view! { <Badge libelle="Interne ce soir" ton=TonEtat::Avertissement/> })}
            {(f.presentations_refusees > 0).then(|| view! { <p>{format!("{} présentation(s) refusée(s).", f.presentations_refusees)}</p> })}
            {remise.map(|r| view! { <p>{r}</p> })}
        </div>
        {f.majeur.then(|| view! { <Case id=format!("smv-accord-{mouvement}") libelle="Élève majeur : il accepte qu'on prévienne sa famille" coche=accord/> })}
        <ul class="voy-liste voy-liste--simple">
            {f.joignables.iter().cloned().map(|j| view! { <Personne mouvement=mouvement j=j accord=accord ecriture=ecriture/> }).collect_view()}
        </ul>
        {f.appels.iter().map(|a| {
            let nom = a.personne_id.and_then(|id| noms.iter().find(|(i, _)| *i == id)).map_or("Personne", |(_, n)| n.as_str()).to_string();
            view! { <p>{format!("Appel à {nom} le {} : {}", date_heure_paris(a.appele_le), libelle_de(&RESULTATS_APPEL, &a.resultat))}</p> }
        }).collect_view()}
        <div class="smv-formulaire">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let a = accord.get_untracked();
                ecriture.lancer(async move { session::client().sante_demander_rappel(mouvement, a).await.map(|_| "Demande de rappel envoyée.".to_string()) });
            })>{if f.rappel_demande { "Redemander un rappel" } else { "Demander un rappel" }}</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let a = accord.get_untracked();
                ecriture.lancer(async move { session::client().sante_informer_famille(mouvement, a).await.map(|()| "Famille informée, sans motif.".to_string()) });
            })>"Informer la famille"</Bouton>
        </div>
        {(!deja_remis).then(|| view! { <Remettre mouvement=mouvement joignables=f.joignables.clone() accord=accord ecriture=ecriture/> })}
    }
}

#[component]
fn Personne(
    mouvement: Uuid,
    j: Joignable,
    accord: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let resultat = RwSignal::new("joint".to_string());
    let personne = j.personne_id;
    // Autorisée : seule l'absence de pièce se refuse ; sinon le serveur calcule la cause.
    let cause = if j.peut_recuperer {
        "piece_absente"
    } else {
        "non_autorisee"
    };
    let refus = if j.peut_recuperer {
        format!("{} se présente sans pièce d'identité : refuser", j.nom)
    } else {
        format!("{} se présente : refuser", j.nom)
    };
    view! {
        <li class="voy-ligne">
            <span>{resume_joignable(&j)}</span>
            <Selection id=format!("smv-appel-{mouvement}-{personne}") libelle=format!("Résultat de l'appel à {}", j.nom) valeur=resultat options=options_de(&RESULTATS_APPEL, None)/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let r = resultat.get_untracked();
                let a = accord.get_untracked();
                ecriture.lancer(async move { session::client().sante_appeler_famille(mouvement, personne, &r, a).await.map(|_| "Appel consigné.".to_string()) });
            })>"Consigner l'appel"</Bouton>
            <Refuser mouvement=mouvement personne=Some(personne) cause=cause libelle=refus ecriture=ecriture/>
        </li>
    }
}

#[component]
fn Remettre(
    mouvement: Uuid,
    joignables: Vec<Joignable>,
    accord: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let mode = RwSignal::new("famille".to_string());
    let personne = RwSignal::new(String::new());
    let piece = RwSignal::new(false);
    let preuve = RwSignal::new("remis_a".to_string());
    let autorisees: Vec<(String, String)> = joignables
        .iter()
        .filter(|j| j.peut_recuperer)
        .map(|j| (j.personne_id.to_string(), j.nom.clone()))
        .collect();
    let accompagne = move || matches!(mode.get().as_str(), "famille" | "transport_famille");
    let remettre = Callback::new(move |_| {
        let m = mode.get_untracked();
        let avec = matches!(m.as_str(), "famille" | "transport_famille");
        let s = RemiseSaisie {
            mode: m,
            personne_id: avec
                .then(|| personne.get_untracked().parse().ok())
                .flatten(),
            piece_controlee: avec && piece.get_untracked(),
            preuve: avec.then(|| preuve.get_untracked()),
            accord_majeur: accord.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .sante_remettre(mouvement, &s)
                .await
                .map(|()| "Remise enregistrée.".to_string())
        });
    });
    view! {
        <h4>"Remettre l'élève"</h4>
        <div class="smv-formulaire">
            <Selection id=format!("smv-mode-{mouvement}") libelle="Départ" valeur=mode options=options_de(&MODES_REMISE, None)/>
            {move || accompagne().then(|| {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir".to_string())).chain(autorisees.clone()).collect();
                view! {
                    <Selection id=format!("smv-qui-{mouvement}") libelle="Personne autorisée" valeur=personne options=options/>
                    <Case id=format!("smv-piece-{mouvement}") libelle="Pièce d'identité contrôlée" coche=piece/>
                    <Selection id=format!("smv-preuve-{mouvement}") libelle="Preuve" valeur=preuve options=options_de(&PREUVES, None)/>
                }
            })}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=remettre>"Enregistrer la remise"</Bouton>
        </div>
        <Refuser mouvement=mouvement personne=None cause="inconnue" libelle="Une personne inconnue se présente : refuser".to_string() ecriture=ecriture/>
    }
}

/// Consigne qu'une personne s'est présentée et ne peut pas emmener l'élève.
#[component]
fn Refuser(
    mouvement: Uuid,
    personne: Option<Uuid>,
    cause: &'static str,
    libelle: String,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            ecriture.lancer(async move { session::client().sante_refuser_presentation(mouvement, personne, cause).await });
        })>{libelle}</Bouton>
    }
}
