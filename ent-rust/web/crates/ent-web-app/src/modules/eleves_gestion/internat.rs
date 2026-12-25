//! Chambre d'un interne : affecter, changer de chambre ou clore l'affectation en cours d'année.
//! L'entrée et la sortie de l'internat passent par le changement de régime.

use ent_types::internat::{AffectationSaisieDto, ChangementChambreDto};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{date, options, MOTIFS_CHAMBRE};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn Chambre(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let sejours = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sejours_internat(eleve).await }
    });
    let actuelle = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let jour = aujourdhui();
            session::client()
                .affectations_internat_du(jour)
                .await
                .map(|l| l.into_iter().find(|a| a.eleve_id == eleve))
        }
    });
    let chambres = LocalResource::new(|| async { session::client().chambres_internat().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let chambre = RwSignal::new(String::new());
    let effet = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let placer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let Ok(chambre_id) = chambre.get_untracked().parse::<Uuid>() else {
            return erreur.set(Some("Choisissez une chambre.".into()));
        };
        let jour = match date(&effet.get_untracked(), "la date") {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let code = motif.get_untracked();
        let deja = matches!(actuelle.get_untracked(), Some(Ok(Some(_))));
        if deja && code.is_empty() {
            return erreur.set(Some("Choisissez le motif du changement.".into()));
        }
        ecriture.lancer(async move {
            if deja {
                session::client()
                    .changer_chambre_internat(
                        eleve,
                        &ChangementChambreDto {
                            chambre_id,
                            lit_id: None,
                            date_effet: jour,
                            motif_code: code,
                            besoin_accessibilite: false,
                        },
                    )
                    .await?;
                Ok("Changement de chambre enregistré.".to_string())
            } else {
                session::client()
                    .affecter_chambre_internat(&AffectationSaisieDto {
                        eleve_id: eleve,
                        chambre_id,
                        lit_id: None,
                        debut: jour,
                        motif_code: (!code.is_empty()).then_some(code),
                        besoin_accessibilite: false,
                    })
                    .await?;
                Ok("Chambre attribuée.".to_string())
            }
        });
    };
    let clore = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let Some(Ok(Some(a))) = actuelle.get_untracked() else {
            return;
        };
        let jour = match date(&fin.get_untracked(), "le dernier jour dans la chambre") {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        ecriture.lancer(async move {
            session::client()
                .clore_affectation_internat(a.id, jour)
                .await?;
            Ok("Affectation close.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="g-internat">
            <h2 id="g-internat">"Internat"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match sejours.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des séjours…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sejours.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucun séjour à l'internat enregistré. Pour l'y faire entrer (ou si son régime est déjà « interne »), enregistrez le régime « Interne » à la bonne date."</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|s| {
                            let periode = match s.au {
                                Some(f) => format!("du {} au {}", s.du.format("%d/%m/%Y"), f.format("%d/%m/%Y")),
                                None => format!("depuis le {}", s.du.format("%d/%m/%Y")),
                            };
                            view! { <li class="ui-liste__element">{format!("Interne {periode}")}</li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <p>{move || match actuelle.get() {
                Some(Ok(Some(a))) => format!(
                    "Chambre actuelle : {} depuis le {}.",
                    a.chambre_label.unwrap_or_else(|| "non nommée".into()),
                    a.debut.format("%d/%m/%Y")
                ),
                Some(Ok(None)) => "Aucune chambre attribuée aujourd'hui.".to_string(),
                Some(Err(_)) => "La chambre actuelle n'a pas pu être lue.".to_string(),
                None => "Chargement…".to_string(),
            }}</p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=placer novalidate>
                {move || {
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(chambres.get().and_then(Result::ok).unwrap_or_default().into_iter()
                        .filter(|c| c.actif)
                        .map(|c| (c.id.to_string(), format!("{} · {} (étage {})", c.code, c.batiment, c.etage))));
                    let vide = o.len() == 1 && chambres.get().is_some_and(|l| l.is_ok());
                    view! {
                        <Selection id="ch-chambre" libelle="Nouvelle chambre" valeur=chambre options=o requis=true/>
                        {vide.then(|| view! {
                            <p class="texte-attenue">"Aucune chambre ouverte dans l'établissement."</p>
                        })}
                    }
                }}
                <ChampTexte id="ch-date" libelle="À partir du" valeur=effet genre="date" requis=true/>
                <Selection id="ch-motif" libelle="Motif" valeur=motif options=options("Choisir…", &MOTIFS_CHAMBRE)/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Attribuer la chambre"</Bouton>
            </form>
            {move || matches!(actuelle.get(), Some(Ok(Some(_)))).then(|| view! {
                <form class="pile" on:submit=clore novalidate>
                    <ChampTexte id="ch-fin" libelle="Libérer la chambre : dernier jour" valeur=fin genre="date"/>
                    <Bouton variante=Variante::Secondaire soumettre=true
                        en_cours=Signal::derive(move || ecriture.en_cours.get())>"Libérer la chambre"</Bouton>
                </form>
            })}
        </section>
    }
}
