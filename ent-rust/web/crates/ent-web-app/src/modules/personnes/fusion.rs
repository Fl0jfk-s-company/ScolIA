//! Fusion de deux fiches d'une même personne : la fiche ouverte est conservée, l'autre absorbée.
//! Les effets sont dits avant la confirmation ; annulable 30 jours.

use chrono::Utc;
use ent_types::dossier::{FusionBody, FusionDto, PersonneDto, PersonneTrouveeDto};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, Niveau, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{annulable, fusions_de, nb_liens, nom_complet};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Fusion(personne: PersonneDto, apres: Callback<()>) -> impl IntoView {
    let cible = personne.id;
    let nom_cible = nom_complet(&personne);
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pers_fusions().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        apres.run(());
    }));
    let q = RwSignal::new(String::new());
    let trouves = RwSignal::new(None::<Vec<PersonneTrouveeDto>>);
    let source = RwSignal::new(None::<(Uuid, String)>);
    let motif = RwSignal::new(String::new());
    let verifie = RwSignal::new(false);
    let direction = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let texte = q.get_untracked().trim().to_string();
        if texte.chars().count() < 2 {
            return erreur.set(Some("Saisissez au moins 2 caractères.".into()));
        }
        spawn_local(async move {
            match session::client().personnes_rechercher(&texte).await {
                Ok(l) => trouves.set(Some(
                    l.into_iter().filter(|t| t.personne.id != cible).collect(),
                )),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    let fusionner = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let Some((id, _)) = source.get_untracked() else {
            ecriture.manque("Choisissez la fiche à fusionner.");
            return;
        };
        let m = motif.get_untracked().trim().to_string();
        if m.chars().count() < 3 {
            return erreur.set(Some("Indiquez le motif de la fusion.".into()));
        }
        if !verifie.get_untracked() {
            return erreur.set(Some(
                "Confirmez qu'il s'agit bien de la même personne.".into(),
            ));
        }
        let body = FusionBody {
            source_id: id,
            cible_id: cible,
            motif: m,
            confirmation_direction: direction.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().pers_fusionner(&body).await?;
            source.set(None);
            trouves.set(None);
            motif.set(String::new());
            verifie.set(false);
            Ok("Fiches fusionnées. Vous pouvez annuler pendant 30 jours.".to_string())
        });
    };
    let a_annuler = RwSignal::new(None::<Uuid>);
    let confirmer_ouvert = RwSignal::new(false);
    let annuler = Callback::new(move |_| {
        let Some(id) = a_annuler.get_untracked() else {
            return;
        };
        confirmer_ouvert.set(false);
        ecriture.lancer(async move {
            session::client().pers_defusionner(id).await?;
            Ok("Fusion annulée.".to_string())
        });
    });
    let nom_conservee = StoredValue::new(nom_cible);
    view! {
        <section class="classe-section" aria-labelledby="fusion-titre">
            <h2 id="fusion-titre">"Fusionner un doublon"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" role="search" on:submit=chercher novalidate>
                <ChampTexte id="fusion-q" libelle="Nom de la fiche en double" valeur=q genre="search" autocomplete="off"/>
                <Bouton soumettre=true variante=Variante::Secondaire>"Chercher le doublon"</Bouton>
            </form>
            {move || trouves.get().map(|l| view! {
                <ul class="ui-liste">
                    {l.is_empty().then(|| view! { <li class="ui-liste__element">"Aucune autre fiche ne correspond."</li> })}
                    {l.into_iter().map(|t| {
                        let nom = nom_complet(&t.personne);
                        let detail = format!(
                            "{} · {}",
                            if t.personne.a_compte { "avec compte" } else { "sans compte" },
                            nb_liens(t.nb_liens)
                        );
                        let (id, pour) = (t.personne.id, nom.clone());
                        view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <a class="ui-liste__titre" href=format!("/web/personnes/{id}")>{nom.clone()}</a>
                                    <span class="ui-liste__detail">{detail}</span>
                                </div>
                                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Choisir {nom} comme doublon")
                                    on_click=Callback::new(move |_| source.set(Some((id, pour.clone()))))>
                                    "Choisir"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {move || source.get().map(|(_, absorbee)| view! {
                <form class="pile" on:submit=fusionner novalidate>
                    <Alerte niveau=Niveau::Avertissement titre="Effets de la fusion">
                        <p>{format!("Fiche conservée : {}. Fiche absorbée : {absorbee}.", nom_conservee.get_value())}</p>
                        <ul>
                            <li>"Les liens avec les élèves et les contacts d'urgence passent sur la fiche conservée ; les doublons sont retirés."</li>
                            <li>"Le compte de connexion suit si la fiche conservée n'en a pas."</li>
                            <li>"Les coordonnées de la fiche absorbée ne sont pas recopiées : vérifiez-les avant de fusionner."</li>
                            <li>"La fiche absorbée ne sert plus. La fusion est annulable pendant 30 jours."</li>
                        </ul>
                    </Alerte>
                    <ZoneTexte id="fusion-motif" libelle="Motif de la fusion" valeur=motif requis=true/>
                    <Case id="fusion-verifie" libelle="J'ai vérifié qu'il s'agit bien de la même personne" coche=verifie/>
                    <Case id="fusion-direction" libelle="Confirmation de la direction (personne « ne pas solliciter »)" coche=direction/>
                    <Bouton soumettre=true variante=Variante::Danger
                        en_cours=Signal::derive(move || ecriture.en_cours.get())>"Fusionner les fiches"</Bouton>
                </form>
            })}
            <h3>"Fusions de cette fiche"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des fusions…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => {
                    let l: Vec<FusionDto> = fusions_de(&l, cible);
                    if l.is_empty() {
                        view! { <p class="texte-attenue">"Aucune fusion."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="ui-liste">
                                {l.into_iter().map(|f| {
                                    let sens = if f.cible_id == cible { "Un doublon a été absorbé" } else { "Cette fiche a été absorbée" };
                                    let mut detail = format!("le {} · {}", f.fusionne_le.format("%d/%m/%Y"), f.motif);
                                    if f.annule_le.is_some() {
                                        detail.push_str(" · annulée");
                                    }
                                    let possible = annulable(&f, Utc::now());
                                    let id = f.id;
                                    view! {
                                        <li class="ui-liste__element">
                                            <div class="ui-liste__principal">
                                                <span class="ui-liste__titre">{sens}</span>
                                                <span class="ui-liste__detail">{detail}</span>
                                            </div>
                                            {possible.then(|| view! {
                                                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Annuler la fusion du {}", f.fusionne_le.format("%d/%m/%Y"))
                                                    on_click=Callback::new(move |_| { a_annuler.set(Some(id)); confirmer_ouvert.set(true); })>
                                                    "Annuler la fusion"
                                                </Bouton>
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            }}
            <Confirmation ouvert=confirmer_ouvert id="fusion-annuler" titre="Annuler cette fusion ?"
                message="La fiche absorbée est restaurée avec ses liens et ses contacts, tels qu'avant la fusion."
                libelle_confirmer="Annuler la fusion" libelle_annuler="Retour" danger=true on_confirmer=annuler/>
        </section>
    }
}
