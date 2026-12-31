//! Socle 17, lot AN12 : écrans d'affichage (direction) et page publique affichée dans le hall.

use std::time::Duration;

use ent_types::publications_an8::{EcranBody, MarqueEcranBody};
use ent_web_ui::{Bouton, Case, ChampTexte, EnTetePage, Squelette, Taille, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_location;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageEcrans() -> impl IntoView {
    let ecrans = LocalResource::new(|| async { session::client().ecrans_hall().await });
    let candidates = LocalResource::new(|| async { session::client().candidates_ecran().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        ecrans.refetch();
        candidates.refetch();
    }));
    let libelle = RwSignal::new(String::new());
    let emplacement = RwSignal::new(String::new());
    let debut = RwSignal::new("07:00".to_string());
    let fin = RwSignal::new("19:00".to_string());
    let sans_nom = RwSignal::new(false);
    let adresse: RwSignal<Option<String>> = RwSignal::new(None);
    view! {
        <Title text="Écrans d'affichage"/>
        <EnTetePage
            surtitre="Communication".to_string()
            titre="Écrans d'affichage".to_string()
            sous_titre="Un écran ne montre que les publications que vous marquez, sans aucun nom d'élève ni de personnel.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || adresse.get().map(|a| view! {
            <p role="status">"Adresse à ouvrir sur l'appareil (affichée une seule fois) : "<code>{a}</code></p>
        })}
        <section class="ra-section">
            <h2 class="vs-section-titre">"Appareils"</h2>
            {move || match ecrans.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des écrans…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecrans.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|e| {
                            let id = e.id;
                            let horaires = RwSignal::new(e.horaires.clone());
                            view! {
                                <li class="jvs-ligne">
                                    <span>{format!(
                                        "{} — {} ({} à {}){}",
                                        e.libelle, e.emplacement, e.heure_debut, e.heure_fin,
                                        if e.revoque { " · révoqué" } else { "" }
                                    )}</span>
                                    {(!e.revoque).then(|| view! {
                                        <ZoneTexte id=format!("ecr-horaires-{id}") libelle="Horaires d'ouverture affichés" valeur=horaires/>
                                        <Bouton
                                            variante=Variante::Secondaire
                                            taille=Taille::Compacte
                                            en_cours=ecriture.en_cours
                                            libelle_accessible=format!("Enregistrer les horaires de {}", e.libelle)
                                            on_click=Callback::new(move |_| {
                                                let h = horaires.get_untracked();
                                                ecriture.lancer(async move {
                                                    session::client().horaires_ecran(id, &h).await?;
                                                    Ok("Horaires enregistrés.".to_string())
                                                })
                                            })
                                        >
                                            "Enregistrer les horaires"
                                        </Bouton>
                                        <Bouton
                                            variante=Variante::Secondaire
                                            taille=Taille::Compacte
                                            en_cours=ecriture.en_cours
                                            libelle_accessible=format!("Révoquer {}", e.libelle)
                                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().revoquer_ecran(id).await?;
                                                Ok("Écran révoqué.".to_string())
                                            }))
                                        >
                                            "Révoquer"
                                        </Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="ecr-nom" libelle="Nom de l'écran" valeur=libelle/>
            <ChampTexte id="ecr-lieu" libelle="Emplacement" valeur=emplacement/>
            <ChampTexte id="ecr-debut" libelle="Allumé à partir de" valeur=debut genre="time"/>
            <ChampTexte id="ecr-fin" libelle="Jusqu'à" valeur=fin genre="time"/>
            <Bouton
                variante=Variante::Primaire
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    let b = EcranBody {
                        libelle: libelle.get_untracked(),
                        emplacement: emplacement.get_untracked(),
                        heure_debut: debut.get_untracked(),
                        heure_fin: fin.get_untracked(),
                    };
                    ecriture.lancer(async move {
                        let cree = session::client().declarer_ecran(&b).await?;
                        adresse.set(Some(format!("/web/ecran#{}", cree.jeton)));
                        Ok("Écran déclaré.".to_string())
                    });
                })
            >
                "Déclarer l'écran"
            </Bouton>
        </section>
        <section class="ra-section">
            <h2 class="vs-section-titre">"Publications à l'écran"</h2>
            <Case id="ecr-sans-nom" libelle="J'ai relu : le texte ne cite ni élève ni membre du personnel" coche=sans_nom/>
            {move || match candidates.get() {
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|c| {
                            let id = c.id;
                            let marquee = c.marquee;
                            view! {
                                <li class="jvs-ligne">
                                    <span>{c.titre.clone()}{if marquee { " · à l'écran" } else { "" }}</span>
                                    <Bouton
                                        variante=Variante::Secondaire
                                        taille=Taille::Compacte
                                        en_cours=ecriture.en_cours
                                        libelle_accessible=format!("Affichage écran de {}", c.titre)
                                        on_click=Callback::new(move |_| {
                                            let b = MarqueEcranBody {
                                                afficher: !marquee,
                                                sans_nom_confirme: sans_nom.get_untracked(),
                                            };
                                            ecriture.lancer(async move {
                                                session::client().marquer_ecran(id, &b).await?;
                                                sans_nom.set(false);
                                                Ok("Enregistré.".to_string())
                                            });
                                        })
                                    >
                                        {if marquee { "Retirer de l'écran" } else { "Afficher à l'écran" }}
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

/// Page publique, sans session : le jeton de l'appareil est dans le fragment de l'adresse (jamais envoyé au serveur
/// dans l'URL). Relue chaque minute.
#[component]
pub fn PageEcranHall() -> impl IntoView {
    let location = use_location();
    let tour = RwSignal::new(0u32);
    let flux = LocalResource::new(move || {
        tour.track();
        let jeton = location.hash.get().trim_start_matches('#').to_string();
        async move { session::client().flux_ecran(jeton).await }
    });
    Effect::new(move |_| {
        if let Ok(h) = set_interval_with_handle(
            move || tour.update(|t| *t = t.wrapping_add(1)),
            Duration::from_secs(60),
        ) {
            on_cleanup(move || h.clear());
        }
    });
    view! {
        <Title text="Affichage"/>
        <main class="ra-section">
            {move || match flux.get() {
                Some(Ok(f)) if f.ouvert => view! {
                    <h1>{f.emplacement}</h1>
                    {f.alerte.map(|a| view! { <p role="alert"><strong>{a}</strong></p> })}
                    {(!f.cours_annules.is_empty()).then(|| view! {
                        <section>
                            <h2>"Cours annulés aujourd'hui"</h2>
                            <ul>{f.cours_annules.into_iter().map(|c| view! { <li>{c}</li> }).collect_view()}</ul>
                        </section>
                    })}
                    {(!f.menus.is_empty()).then(|| view! {
                        <section>
                            <h2>"Au menu aujourd'hui"</h2>
                            <p>{f.menus.join(" · ")}</p>
                        </section>
                    })}
                    {(!f.horaires.is_empty()).then(|| view! {
                        <section>
                            <h2>"Horaires d'ouverture"</h2>
                            <p style="white-space: pre-line">{f.horaires.clone()}</p>
                        </section>
                    })}
                    {f.publications.into_iter().map(|a| view! {
                        <article>
                            <h2>{a.titre}</h2>
                            {a.chapeau.map(|c| view! { <p><strong>{c}</strong></p> })}
                            <p style="white-space: pre-line">{a.corps}</p>
                        </article>
                    }).collect_view()}
                }.into_any(),
                Some(Ok(f)) => view! {
                    <h1>"Bienvenue"</h1>
                    {f.alerte.map(|a| view! { <p role="alert"><strong>{a}</strong></p> })}
                }.into_any(),
                Some(Err(_)) => view! { <p role="status">"Écran non disponible."</p> }.into_any(),
                None => ().into_any(),
            }}
        </main>
    }
}
