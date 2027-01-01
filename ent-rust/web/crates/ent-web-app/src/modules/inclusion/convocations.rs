//! « Mes convocations » (socle 35, W2) : `/web/inclusion/mes-convocations`. Les réunions de suivi auxquelles la
//! personne est convoquée : nature, élève, jour, heure, lieu, statut, qualité du convoqué et, une fois la réunion
//! diffusée, le relevé codé des décisions (jamais le compte rendu). La famille et l'élève peuvent demander le texte
//! de la convocation dans une autre langue : il n'est montré que s'il porte bien cette langue, avec la mention que seul
//! le texte français fait foi. Chaque lecture est tracée côté serveur : la liste n'est relue que sur demande.

use ent_types::inclusion::MaConvocationDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::convocations_modele::{
    langue_demandee, libelle_decision, libelle_nature, libelle_qualite, libelle_statut,
    modele_a_afficher, ordonner,
};
use super::modeles_modele::sens_texte;
use crate::noyau::acces_inclusion::AccesInclusion;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_complete};

#[component]
pub fn PageMesConvocations() -> impl IntoView {
    let acces = LocalResource::new(|| async { session::client().inclusion_mes_acces().await });
    let langue = RwSignal::new(None::<String>);
    view! {
        <Title text="Mes convocations"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Mes convocations".to_string()
            sous_titre="Les réunions de suivi auxquelles vous êtes convoqué.".to_string()
        />
        {move || match acces.get() {
            // La langue ne concerne que la famille et l'élève ; la liste se charge sans attendre la sonde.
            Some(Ok(dto)) => {
                let a = AccesInclusion::new(dto);
                (a.famille() || a.eleve()).then(|| view! { <ChoixLangue langue=langue/> })
            }
            _ => None,
        }}
        <Liste langue=langue/>
    }
}

#[component]
fn ChoixLangue(langue: RwSignal<Option<String>>) -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let appliquer = move |_| match langue_demandee(&saisie.get_untracked()) {
        Ok(l) => {
            erreur.set(None);
            langue.set(l);
        }
        Err(m) => erreur.set(Some(m.to_string())),
    };
    view! {
        <section aria-labelledby="inc-cv-langue">
            <h2 id="inc-cv-langue" class="vs-section-titre">"Langue de la convocation"</h2>
            <p class="texte-attenue">
                "Si l'établissement a validé un texte dans votre langue, il s'affiche en plus du français. Seul le texte français fait foi."
            </p>
            <ChampTexte
                id="inc-cv-langue-code"
                libelle="Langue (code de 2 ou 3 lettres)"
                valeur=saisie
                aide="Par exemple ar, uk, ro. En minuscules, sans espace. Laissez vide pour le français seul."
                erreur=erreur
            />
            <Bouton variante=Variante::Secondaire on_click=Callback::new(appliquer)>"Afficher dans cette langue"</Bouton>
        </section>
    }
}

#[component]
fn Liste(langue: RwSignal<Option<String>>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let l = langue.get();
        async move {
            session::client()
                .inclusion_mes_convocations(l.as_deref())
                .await
        }
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des convocations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune convocation" message="Vous n'êtes convoqué à aucune réunion pour le moment."/>
            }.into_any(),
            Some(Ok(l)) => {
                let demandee = langue.get_untracked();
                view! {
                    <ul class="jvs-liste">
                        {ordonner(&l, aujourdhui()).into_iter().cloned().map(|c| view! { <li class="jvs-ligne"><Convocation c=c langue=demandee.clone()/></li> }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Convocation(c: MaConvocationDto, langue: Option<String>) -> impl IntoView {
    let titre = format!(
        "{} : {} {}",
        libelle_nature(&c.nature),
        c.prenom.trim(),
        c.nom.trim()
    );
    let quand = match c.heure {
        Some(h) => format!("{} à {}", date_complete(c.jour), h.format("%Hh%M")),
        None => date_complete(c.jour),
    };
    let ton = match c.statut.as_str() {
        "tenue" => TonEtat::Ok,
        "annulee" => TonEtat::Mal,
        _ => TonEtat::Info,
    };
    let modele = modele_a_afficher(&c, langue.as_deref()).cloned();
    let reunion = c.reunion_id;
    let accuse_convocation = RwSignal::new(c.accuse_convocation);
    let accuse_releve = RwSignal::new(c.accuse_releve);
    let a_releve = c.releve.is_some();
    let ecriture = crate::noyau::ecriture::Ecriture::nouveau(Callback::new(|_| {}));
    let accuser = move |objet: &'static str, fait: RwSignal<bool>| {
        ecriture.lancer(async move {
            session::client()
                .inclusion_convocation_accuser(reunion, objet)
                .await?;
            fait.set(true);
            Ok("Réception notée.".to_string())
        });
    };
    view! {
        <article>
            <h3 class="vs-section-titre">{titre}</h3>
            <p>
                {quand}
                {c.lieu.clone().map(|l| format!(" · {l}"))}
                " "
                <Badge libelle=libelle_statut(&c.statut) ton=ton/>
            </p>
            <p class="texte-attenue">{format!("Vous êtes convoqué en tant que : {}.", libelle_qualite(&c.qualite).to_lowercase())}</p>
            {c.releve.clone().map(|r| view! {
                <h4>"Décisions de la réunion"</h4>
                {if r.is_empty() {
                    view! { <p class="texte-attenue">"Aucune décision enregistrée."</p> }.into_any()
                } else {
                    view! {
                        <ul>
                            {r.into_iter().map(|d| view! {
                                <li>
                                    {libelle_decision(&d.decision)}
                                    {d.mesure_libelle.map(|m| format!(" : {m}"))}
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            })}
            {modele.map(|m| {
                let sens = sens_texte(&m.langue);
                view! {
                    <h4>"Texte de la convocation"</h4>
                    <Alerte niveau=Niveau::Info titre="Traduction indicative : seul le texte français fait foi."/>
                    <div class="inc-texte" lang=m.langue.clone() dir=sens>{m.texte.clone()}</div>
                }
            })}
            <crate::noyau::ecriture::RetourEcriture ecriture=ecriture/>
            {move || (!accuse_convocation.get()).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| accuser("convocation", accuse_convocation))>
                    "J'ai bien reçu la convocation"
                </Bouton>
            })}
            {move || (a_releve && !accuse_releve.get()).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| accuser("releve", accuse_releve))>
                    "J'ai pris connaissance du relevé"
                </Bouton>
            })}
        </article>
    }
}
