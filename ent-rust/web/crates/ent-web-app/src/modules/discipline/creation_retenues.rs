//! Créer les séances de retenue (`discipline.retenues.gerer`) : une séance ponctuelle, ou la retenue de chaque
//! semaine dont les séances se génèrent sur une période. Sans séance, aucune retenue ne peut être placée.

use ent_types::discipline_d2::GabaritRetenueDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_d2::{
    bilan_generation, corps_gabarit, corps_seance_retenue, fenetre_valide, libelle_gabarit, JOURS,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// `apres` : relire le planning quand des séances ont été créées.
#[component]
pub(super) fn CreationRetenues(apres: Callback<()>) -> impl IntoView {
    view! {
        <UneSeance apres=apres/>
        <ChaqueSemaine apres=apres/>
    }
}

#[component]
fn UneSeance(apres: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| apres.run(())));
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let capacite = RwSignal::new(String::new());
    let creer = move |_| match corps_seance_retenue(
        &jour.get_untracked(),
        &debut.get_untracked(),
        &fin.get_untracked(),
        &lieu.get_untracked(),
        &capacite.get_untracked(),
    ) {
        Ok(b) => ecriture.lancer(async move {
            session::client()
                .discipline_creer_seance_retenue(&b)
                .await
                .map(|_| "Séance de retenue créée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section aria-labelledby="ret-une">
            <h2 id="ret-une" class="vs-section-titre">"Créer une séance"</h2>
            <RetourEcriture ecriture=ecriture/>
            <div class="dis-ligne">
                <ChampTexte id="ret-s-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
                <ChampTexte id="ret-s-debut" libelle="Début" valeur=debut genre="time" requis=true/>
                <ChampTexte id="ret-s-fin" libelle="Fin" valeur=fin genre="time" requis=true/>
                <ChampTexte id="ret-s-lieu" libelle="Lieu" valeur=lieu requis=true/>
                <ChampTexte id="ret-s-places" libelle="Places" valeur=capacite genre="number" requis=true/>
            </div>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Créer la séance"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn ChaqueSemaine(apres: Callback<()>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        apres.run(());
    }));
    let gabarits = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_gabarits_retenue().await }
    });
    let libelle = RwSignal::new(String::new());
    let jour = RwSignal::new("3".to_string());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let capacite = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let ajouter = move |_| match corps_gabarit(
        &libelle.get_untracked(),
        &jour.get_untracked(),
        &debut.get_untracked(),
        &fin.get_untracked(),
        &lieu.get_untracked(),
        &capacite.get_untracked(),
    ) {
        Ok(b) => ecriture.lancer(async move {
            session::client()
                .discipline_creer_gabarit_retenue(&b)
                .await
                .map(|_| "Retenue de la semaine enregistrée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let generer = move |_| match fenetre_valide(&du.get_untracked(), &au.get_untracked()) {
        Ok((d, a)) => ecriture.lancer(async move {
            session::client()
                .discipline_generer_seances_retenue(d, a)
                .await
                .map(|b| bilan_generation(&b))
        }),
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let jours: Vec<(String, String)> = JOURS
        .iter()
        .enumerate()
        .map(|(i, j)| ((i + 1).to_string(), (*j).to_string()))
        .collect();
    view! {
        <section aria-labelledby="ret-hebdo">
            <h2 id="ret-hebdo" class="vs-section-titre">"Retenues de chaque semaine"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match gabarits.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des retenues de la semaine…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| gabarits.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <Alerte niveau=Niveau::Info titre="Aucune retenue régulière">"Ajoutez par exemple celle du mercredi après-midi."</Alerte>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|g| view! { <Gabarit g=g ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <div class="dis-ligne">
                <ChampTexte id="ret-g-libelle" libelle="Nom" valeur=libelle requis=true/>
                <Selection id="ret-g-jour" libelle="Jour de la semaine" valeur=jour options=jours requis=true/>
                <ChampTexte id="ret-g-debut" libelle="Début" valeur=debut genre="time" requis=true/>
                <ChampTexte id="ret-g-fin" libelle="Fin" valeur=fin genre="time" requis=true/>
                <ChampTexte id="ret-g-lieu" libelle="Lieu" valeur=lieu requis=true/>
                <ChampTexte id="ret-g-places" libelle="Places" valeur=capacite genre="number" requis=true/>
            </div>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter la retenue de la semaine"</Bouton>
            </div>
            <div class="dis-ligne">
                <ChampTexte id="ret-gen-du" libelle="Créer les séances du" valeur=du genre="date"/>
                <ChampTexte id="ret-gen-au" libelle="au" valeur=au genre="date"/>
            </div>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(generer)>"Créer les séances"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Gabarit(g: GabaritRetenueDto, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = g.id;
    let actif = g.actif;
    let basculer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_activer_gabarit_retenue(id, !actif)
                .await
                .map(|_| "Retenue de la semaine mise à jour.".to_string())
        })
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{g.libelle.clone()}</strong>" · "{libelle_gabarit(&g)}" "
                <Badge
                    libelle=if actif { "Active" } else { "Arrêtée" }
                    ton=if actif { TonEtat::Ok } else { TonEtat::Neutre }
                />
            </p>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(basculer)>
                    {if actif { "Arrêter" } else { "Reprendre" }}
                </Bouton>
            </div>
        </li>
    }
}
