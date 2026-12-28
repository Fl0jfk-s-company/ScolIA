//! Fiche d'urgence imprimable d'un élève (socle 34, SAN-207) : `/web/infirmerie/eleves/:id/urgence`.
//! Fiche v2 (`GET /sante/eleves/{id}/fiche-urgence`) : joignables autorisés, consignes du contexte, trousses,
//! numéros, filigrane nominatif. L'ancienne fiche (`GET /eleves/{id}/fiche-urgence`) ne sert plus que là où les
//! droits diffèrent : conduite à tenir, médecin et téléphone du PAI (niveau complet, personnel de santé), et
//! secours d'un lecteur que la v2 refuse. Elle n'est chargée que sur demande (chaque lecture est tracée).

pub mod modele;

use ent_types::sante::{FicheUrgenceDto, PersonneUrgenceDto};
use ent_web_api::FicheUrgenceSante;
use ent_web_ui::{AccesRefuse, Alerte, Annonce, Bouton, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_complete;
use modele::{
    ancienne_fiche_proposable, libelle_contexte, libelle_niveau, ligne_trousse, options_contextes,
    telephones,
};

#[component]
pub fn PageFicheUrgence() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    view! {
        <Title text="Fiche d'urgence"/>
        {move || match id.get() {
            None => view! { <AccesRefuse message="Identifiant d'élève invalide."/> }.into_any(),
            Some(id) => view! { <Fiche eleve=id/> }.into_any(),
        }}
    }
}

fn imprimer_page(annonce: RwSignal<String>) {
    annonce.set("Ouverture de la fenêtre d'impression.".into());
    #[cfg(feature = "hydrate")]
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[component]
fn Fiche(eleve: Uuid) -> impl IntoView {
    let contexte = RwSignal::new("classe".to_string());
    let fiche = LocalResource::new(move || {
        let c = contexte.get();
        async move { session::client().sante_fiche_urgence_v2(eleve, &c).await }
    });
    let annonce = RwSignal::new(String::new());
    let complet = use_droits_moteur();
    view! {
        <Annonce message=Signal::derive(move || annonce.get())/>
        <div class="sfu-controles">
            <Selection id="sfu-contexte" libelle="Contexte" valeur=contexte options=options_contextes()/>
        </div>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement de la fiche d'urgence…"/> }.into_any(),
            Some(Err(e)) => {
                let ancienne = ancienne_fiche_proposable(&e);
                view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/>
                    {ancienne.then(|| view! {
                        <Ancienne
                            eleve=eleve
                            annonce=annonce
                            secours=true
                            motif="Vos droits ne permettent pas la nouvelle fiche dans ce contexte. L'ancienne fiche minimale suit d'autres droits."
                            bouton="Afficher l'ancienne fiche"
                        />
                    })}
                }.into_any()
            }
            Some(Ok(f)) => view! { <Contenu f=f annonce=annonce/> }.into_any(),
        }}
        {move || complet.get().peut_lire_sante().then(|| view! {
            <Ancienne
                eleve=eleve
                annonce=annonce
                secours=false
                motif="La conduite à tenir et le médecin du PAI, réservés au personnel de santé, ne figurent que sur l'ancienne fiche."
                bouton="Afficher la conduite à tenir du PAI"
            />
        })}
    }
}

#[component]
fn Contenu(f: FicheUrgenceSante, annonce: RwSignal<String>) -> impl IntoView {
    let titre = format!("Fiche d'urgence : {} {}", f.prenom, f.nom);
    let imprimer = Callback::new(move |_| imprimer_page(annonce));
    let identite = [
        f.classe.clone(),
        f.date_naissance
            .map(|d| format!("né(e) le {}", date_complete(d))),
        Some(format!("contexte : {}", libelle_contexte(&f.contexte))),
        Some(format!("niveau {}", libelle_niveau(&f.niveau))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    view! {
        <article class="fiche-urgence" aria-labelledby="urg-titre">
            <header class="fiche-urgence__entete">
                <h1 id="urg-titre">{titre}</h1>
                <p class="texte-attenue">{identite}</p>
                <div class="fiche-urgence__actions">
                    <Bouton on_click=imprimer>"Imprimer"</Bouton>
                </div>
            </header>
            <Alerte niveau=Niveau::Avertissement titre=f.consigne_generale.clone()/>
            {f.consigne_direction.clone().map(|c| view! { <Alerte niveau=Niveau::Erreur titre=c/> })}
            {f.soins_suspendus.clone().map(|c| view! { <Alerte niveau=Niveau::Erreur titre=c/> })}
            <ul class="sfu-numeros" aria-label="Numéros d'urgence">
                {f.numeros.iter().map(|n| view! {
                    <li><strong>{n.numero.clone()}</strong>{format!(" {}", n.libelle)}</li>
                }).collect_view()}
            </ul>
            <section aria-labelledby="urg-consignes">
                <h2 id="urg-consignes">"À respecter"</h2>
                {if f.consignes.is_empty() {
                    view! { <p>"Aucune consigne pour ce contexte."</p> }.into_any()
                } else {
                    view! {
                        <ul>
                            {f.consignes.iter().map(|c| view! { <li>{c.libelle.clone()}</li> }).collect_view()}
                        </ul>
                    }.into_any()
                }}
                {f.conduite_a_tenir.clone().map(|c| view! { <p><strong>{c}</strong></p> })}
            </section>
            {(!f.trousses.is_empty()).then(|| view! {
                <section aria-labelledby="urg-trousses">
                    <h2 id="urg-trousses">"Trousses"</h2>
                    <ul>
                        {f.trousses.iter().map(|t| view! { <li>{ligne_trousse(t)}</li> }).collect_view()}
                    </ul>
                </section>
            })}
            {(!f.adultes_formes.is_empty()).then(|| view! {
                <section aria-labelledby="urg-formes">
                    <h2 id="urg-formes">"Adultes formés au geste"</h2>
                    <p>{f.adultes_formes.join(", ")}</p>
                </section>
            })}
            <section aria-labelledby="urg-resp">
                <h2 id="urg-resp">"Personnes à joindre"</h2>
                {if f.joignables.is_empty() {
                    view! { <p>"Aucune personne joignable enregistrée."</p> }.into_any()
                } else {
                    view! {
                        <ul>
                            {f.joignables.iter().map(|j| {
                                let tel = telephones(j);
                                view! {
                                    <li>
                                        <strong>{j.nom.clone()}</strong>
                                        {format!(" ({}{})", j.relation, if j.titulaire { ", responsable légal" } else { "" })}
                                        {(!tel.is_empty()).then(|| format!(" : {tel}"))}
                                        {if j.peut_recuperer { " · peut venir le chercher" } else { " · ne peut pas venir le chercher" }}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            </section>
            <footer class="texte-attenue">
                <p>{f.filigrane.clone()}</p>
                <p>"À ne pas conserver : détruire après la sortie ou le séjour. Consultation journalisée."</p>
            </footer>
        </article>
    }
}

/// Ancienne fiche, chargée seulement sur demande. `secours` : la fiche entière (la v2 est refusée) ; sinon
/// seulement la partie réservée au personnel de santé.
#[component]
fn Ancienne(
    eleve: Uuid,
    annonce: RwSignal<String>,
    secours: bool,
    motif: &'static str,
    bouton: &'static str,
) -> impl IntoView {
    let demandee = RwSignal::new(false);
    let fiche = LocalResource::new(move || {
        let d = demandee.get();
        async move {
            if d {
                session::client().fiche_urgence(eleve).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <div class="sfu-ancienne">
            <div class="sfu-controles">
                <p class="texte-attenue">{motif}</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demandee.set(true))>{bouton}</Bouton>
            </div>
            {move || demandee.get().then(|| match fiche.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
                Some(Ok(Some(f))) if secours => view! { <FicheAncienne f=f annonce=annonce/> }.into_any(),
                Some(Ok(Some(f))) => view! { <ConduitePai f=f/> }.into_any(),
            })}
        </div>
    }
}

#[component]
fn ConduitePai(f: FicheUrgenceDto) -> impl IntoView {
    if f.niveau != "complete" {
        return view! { <p>"Vos droits ne donnent pas accès à la conduite à tenir du PAI."</p> }
            .into_any();
    }
    view! {
        <section class="fiche-urgence" aria-labelledby="urg-sante">
            <h2 id="urg-sante">"Conduite à tenir (personnel de santé)"</h2>
            <p>{f.protocole_urgence.clone().unwrap_or_else(|| "Aucun protocole d'urgence enregistré.".to_string())}</p>
            <p>
                {f.medecin_nom.clone().map(|m| format!("Médecin : {m}. "))}
                {f.urgence_tel.clone().map(|t| format!("Téléphone d'urgence : {t}."))}
            </p>
        </section>
    }
    .into_any()
}

#[component]
fn FicheAncienne(f: FicheUrgenceDto, annonce: RwSignal<String>) -> impl IntoView {
    let titre = format!("Fiche d'urgence : {} {}", f.prenom, f.nom);
    let imprimer = Callback::new(move |_| imprimer_page(annonce));
    view! {
        <article class="fiche-urgence" aria-labelledby="urg-anc-titre">
            <header class="fiche-urgence__entete">
                <h1 id="urg-anc-titre">{titre}</h1>
                <p class="texte-attenue">
                    {f.classe.clone().unwrap_or_default()}
                    {f.date_naissance.map(|d| format!(" · né(e) le {}", date_complete(d)))}
                </p>
                <div class="fiche-urgence__actions">
                    <Bouton on_click=imprimer>"Imprimer"</Bouton>
                </div>
            </header>
            <Alerte niveau=Niveau::Avertissement titre=f.consigne_generale.clone()/>
            <section aria-labelledby="urg-anc-resp">
                <h2 id="urg-anc-resp">"Responsables"</h2>
                <Personnes liste=f.responsables.clone()/>
            </section>
            <section aria-labelledby="urg-anc-contacts">
                <h2 id="urg-anc-contacts">"Autres contacts d'urgence"</h2>
                <Personnes liste=f.contacts.clone()/>
            </section>
            <section aria-labelledby="urg-anc-contraintes">
                <h2 id="urg-anc-contraintes">"À respecter"</h2>
                {if f.contraintes.is_empty() && !f.trousse_urgence {
                    view! { <p>"Aucune contrainte publiée."</p> }.into_any()
                } else {
                    view! {
                        <ul>
                            {f.trousse_urgence.then(|| view! { <li><strong>"Trousse d'urgence à emporter"</strong>{format!(" : {}", f.trousse_lieu)}</li> })}
                            {f.contraintes.iter().filter(|c| c.code != "trousse_urgence").map(|c| view! { <li>{c.libelle.clone()}</li> }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            </section>
            <footer class="texte-attenue">
                "Document confidentiel, à ne pas conserver : détruire après la sortie ou le séjour. Consultation journalisée."
            </footer>
        </article>
    }
}

#[component]
fn Personnes(liste: Vec<PersonneUrgenceDto>) -> impl IntoView {
    if liste.is_empty() {
        return view! { <p>"Aucune personne enregistrée."</p> }.into_any();
    }
    view! {
        <ul>
            {liste.into_iter().map(|p| {
                let tel = [p.telephone.clone(), p.telephone_2.clone()]
                    .into_iter()
                    .flatten()
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(" / ");
                view! {
                    <li>
                        <strong>{p.nom.clone()}</strong>
                        {format!(" ({})", p.relation)}
                        {(!tel.is_empty()).then(|| format!(" : {tel}"))}
                        {p.peut_recuperer.then_some(" · peut récupérer l'élève")}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}
