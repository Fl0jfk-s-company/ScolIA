//! Anniversaires de la semaine : `/web/anniversaires`. Ni année ni âge. Les droits, le périmètre et les retraits
//! sont tenus par le serveur ; l'import des dates du personnel est réservé à `personnels.gerer`.

pub mod modele;

use ent_types::anniversaires::{ImportAnniversairesBody, ImportAnniversairesResultat};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};
use modele::{jour_mois, jours_utiles, lundi};

#[component]
pub fn PageAnniversaires() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Anniversaires"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Anniversaires".to_string()
            sous_titre="La semaine, sans année ni âge.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Semaine/> }.into_any(),
        }}
    }
}

#[component]
fn Semaine() -> impl IntoView {
    let moteur = use_droits_moteur();
    let decalage = RwSignal::new(0i32);
    let version = RwSignal::new(0u32);
    let fetes = LocalResource::new(move || {
        let du = lundi(aujourdhui(), decalage.get())
            .format("%Y-%m-%d")
            .to_string();
        version.get();
        async move { session::client().anniversaires(&du, 7).await }
    });
    let imprimer = move |_| {
        if let Some(w) = web_sys::window() {
            let _ = w.print();
        }
    };
    view! {
        <div class="ui-barre-action">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decalage.update(|d| *d -= 1))>"Semaine précédente"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decalage.set(0))>"Cette semaine"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decalage.update(|d| *d += 1))>"Semaine suivante"</Bouton>
            <Bouton on_click=Callback::new(imprimer)>"Imprimer"</Bouton>
        </div>
        {move || match fetes.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des anniversaires…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fetes.refetch())/> }.into_any(),
            Some(Ok(a)) => {
                let jours = jours_utiles(a.jours);
                if jours.is_empty() {
                    view! { <EtatVide titre="Personne à fêter" message="Aucun anniversaire à afficher cette semaine."/> }.into_any()
                } else {
                    jours.into_iter().map(|j| view! {
                        <section class="classe-section">
                            <h2>{date_longue(j.date)}</h2>
                            <ul class="ui-liste">
                                {j.eleves.into_iter().map(|e| view! {
                                    <li class="ui-liste__element"><span class="ui-liste__principal">{format!("{} {} · {}", e.prenom, e.nom, e.classe)}</span></li>
                                }).collect_view()}
                                {j.personnels.into_iter().map(|p| {
                                    let fonction = p.fonction.unwrap_or_else(|| "Personnel".to_string());
                                    view! { <li class="ui-liste__element"><span class="ui-liste__principal">{format!("{} {} · {fonction}", p.prenom, p.nom)}</span></li> }
                                }).collect_view()}
                            </ul>
                        </section>
                    }).collect_view().into_any()
                }
            }
        }}
        {move || moteur.get().peut_gerer_personnels().then(|| view! { <Import version=version/> })}
    }
}

#[component]
fn Import(version: RwSignal<u32>) -> impl IntoView {
    let contenu = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<ImportAnniversairesResultat>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let envoyer = move |confirmer: bool| {
        let b = ImportAnniversairesBody {
            contenu: contenu.get_untracked(),
            confirmer,
        };
        ecriture.lancer(async move {
            let r = session::client().importer_anniversaires(&b).await?;
            let message = if r.enregistre {
                format!("{} date(s) enregistrée(s).", r.reconnus.len())
            } else {
                "Aperçu prêt : rien n'est encore enregistré.".to_string()
            };
            apercu.set(Some(r));
            Ok(message)
        });
    };
    // Le texte modifié rend l'aperçu périmé : la confirmation disparaît.
    Effect::new(move |_| {
        contenu.track();
        apercu.set(None);
    });
    view! {
        <section class="classe-section" aria-labelledby="anniv-import">
            <h2 id="anniv-import">"Ajouter les anniversaires du personnel"</h2>
            <ZoneTexte id="anniv-contenu" libelle="Une personne par ligne : Nom ; Prénom ; JJ/MM" valeur=contenu
                aide="Collez depuis un tableur. Seuls le jour et le mois sont gardés."/>
            <div class="ui-barre-action">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(false))>"Voir l'aperçu"</Bouton>
            </div>
            <RetourEcriture ecriture=ecriture/>
            {move || apercu.get().map(|r| {
                let n = r.reconnus.len();
                let enregistre = r.enregistre;
                view! {
                    {(!r.refusees.is_empty()).then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Lignes laissées de côté">
                            <ul>{r.refusees.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                        </Alerte>
                    })}
                    <ul class="ui-liste" aria-label="Personnes reconnues">
                        {r.reconnus.into_iter().map(|l| view! {
                            <li class="ui-liste__element"><span class="ui-liste__principal">{format!("{} · {}", l.nom, jour_mois(l.jour, l.mois))}</span></li>
                        }).collect_view()}
                    </ul>
                    {(n > 0 && !enregistre).then(|| view! {
                        <div class="ui-barre-action">
                            <Bouton on_click=Callback::new(move |_| envoyer(true))>{format!("Enregistrer {n} date(s)")}</Bouton>
                        </div>
                    })}
                }
            })}
        </section>
    }
}
