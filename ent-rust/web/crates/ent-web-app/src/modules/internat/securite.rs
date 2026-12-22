//! Sécurité de nuit de l'internat (socle 41, palier I5) : liste des présents en un geste (qui
//! chercher, qui est hors internat, qui est couvert), exercices d'évacuation et de confinement,
//! obligations de l'année, fiche de nuit d'un interne.
//!
//! Routes d'`ent-api/src/internat_securite.rs`. Le serveur décide du périmètre et du masquage des
//! élèves protégés ; une liste limitée au périmètre du demandeur est présentée comme telle, jamais
//! comme complète. Aucune donnée de santé : l'infirmerie n'est qu'un renvoi.

use chrono::Duration;
use ent_types::internat_securite::{FicheNuitDto, ZonePresentsDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Statistique, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_commun::{emplacement, nom_ligne};
use super::modele_securite::{
    avertissement_portee, composer_exercice, duree_texte, libelle_etat_present, libelle_obligation,
    libelle_type_exercice, lignes_triees, titre_zone, ton_etat_present, ton_obligation,
    SaisieExercice, TYPES_EXERCICE,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

#[component]
pub fn PageInternatSecurite() -> impl IntoView {
    let presents =
        LocalResource::new(|| async { session::client().presents_nuit_internat().await });
    let a_faire =
        LocalResource::new(|| async { session::client().exercices_a_faire_internat().await });
    let exercices = LocalResource::new(|| async {
        let au = aujourdhui();
        session::client()
            .exercices_internat(au - Duration::days(365), au)
            .await
    });
    let recharger = Callback::new(move |_| {
        presents.refetch();
        a_faire.refetch();
        exercices.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);

    view! {
        <Title text="Sécurité de nuit"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Sécurité de nuit".to_string()
            sous_titre="Qui est présent, qui chercher, exercices d'évacuation et de confinement. Chaque lecture de liste nominative est journalisée.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p><a href=navigation::INTERNAT>"La nuit"</a></p>
        <section class="ra-section" aria-labelledby="sec-presents">
            <h2 id="sec-presents" class="vs-section-titre">"Présents de nuit"</h2>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| presents.refetch())>"Actualiser la liste"</Bouton>
            {move || match presents.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement des présents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| presents.refetch())/> }.into_any(),
                Some(Ok(p)) => {
                    let (nb_presents, a_chercher, hors, couverts) = (p.presents, p.a_chercher, p.hors_internat, p.couverts);
                    let avert = avertissement_portee(p.portee_restreinte, p.hors_portee);
                    view! {
                        <p class="texte-attenue">{format!("Liste produite le {}", date_heure_paris(p.produite_le))}</p>
                        {avert.map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a/> })}
                        <div class="ra-stats">
                            <Statistique libelle="Présents" valeur=Signal::derive(move || nb_presents.to_string()) ton=TonEtat::Ok/>
                            <Statistique libelle="À chercher" valeur=Signal::derive(move || a_chercher.to_string())
                                ton={if a_chercher > 0 { TonEtat::Mal } else { TonEtat::Neutre }}/>
                            <Statistique libelle="Hors internat" valeur=Signal::derive(move || hors.to_string())/>
                            <Statistique libelle="Couverts" valeur=Signal::derive(move || couverts.to_string())/>
                        </div>
                        {if p.zones.is_empty() {
                            view! { <EtatVide titre="Aucun interne" message="Aucun interne n'est attendu cette nuit dans votre périmètre."/> }.into_any()
                        } else {
                            p.zones.into_iter().map(|z| view! { <TableauZone zone=z/> }).collect_view().into_any()
                        }}
                    }.into_any()
                }
            }}
        </section>
        <section class="ra-section" aria-labelledby="sec-obligations">
            <h2 id="sec-obligations" class="vs-section-titre">"Exercices à faire cette année"</h2>
            {move || match a_faire.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des obligations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_faire.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun bâtiment" message="Aucun bâtiment d'hébergement n'est suivi."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|o| view! {
                            <li class="jvs-ligne">
                                <strong>{o.batiment_libelle.clone().unwrap_or_else(|| "Bâtiment".into())}</strong>
                                <span>{format!("Un exercice de nuit dans le mois de la rentrée (avant le {})", o.echeance_premier_mois.format("%d/%m/%Y"))}</span>
                                <Badge libelle=libelle_obligation(&o.premier_mois) ton=ton_obligation(&o.premier_mois)/>
                                <span>{format!("Deux exercices de nuit avant le {} ({} fait(s))", o.echeance_deux_de_nuit.format("%d/%m/%Y"), o.exercices_de_nuit)}</span>
                                <Badge libelle=libelle_obligation(&o.deux_de_nuit) ton=ton_obligation(&o.deux_de_nuit)/>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="ra-section" aria-labelledby="sec-exercices">
            <h2 id="sec-exercices" class="vs-section-titre">"Exercices des douze derniers mois"</h2>
            {move || match exercices.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des exercices…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| exercices.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun exercice" message="Aucun exercice n'a été enregistré sur la période."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|e| {
                            let compte = match (e.attendus, e.presents_comptes) {
                                (Some(a), Some(p)) => format!("{p} présents comptés sur {a} attendus"),
                                (_, Some(p)) => format!("{p} présents comptés"),
                                _ => "Comptage non renseigné".to_string(),
                            };
                            view! {
                                <li class="jvs-ligne">
                                    <strong>{libelle_type_exercice(&e.type_exercice)}</strong>
                                    <span>{e.batiment_libelle.clone().unwrap_or_default()}</span>
                                    <span class="texte-attenue">{format!("{} · {}", date_heure_paris(e.a), duree_texte(e.duree_secondes))}</span>
                                    {e.de_nuit.then(|| view! { <Badge libelle="De nuit" ton=TonEtat::Info/> })}
                                    <span>{compte}</span>
                                    {e.ecart.filter(|x| *x != 0).map(|x| view! {
                                        <Badge libelle={if x > 0 { format!("{x} manquant(s)") } else { "Comptage incohérent".to_string() }} ton=TonEtat::Mal/>
                                    })}
                                    {e.remplace.then(|| view! { <Badge libelle="Remplacé par une correction" ton=TonEtat::Neutre/> })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || match presents.get() {
            Some(Ok(p)) => {
                let batiments: Vec<(String, String)> = p.zones.iter()
                    .filter_map(|z| z.batiment_id.map(|b| (b, z.batiment_libelle.clone().unwrap_or_else(|| "Bâtiment".into()))))
                    .fold(Vec::new(), |mut v: Vec<(Uuid, String)>, (b, l)| { if !v.iter().any(|(x, _)| *x == b) { v.push((b, l)); } v })
                    .into_iter().map(|(b, l)| (b.to_string(), l)).collect();
                view! { <NouvelExercice batiments=batiments ecriture=ecriture/> }.into_any()
            }
            _ => ().into_any(),
        }}
        <FicheNuit/>
    }
}

#[component]
fn TableauZone(zone: ZonePresentsDto) -> impl IntoView {
    let titre = titre_zone(&zone);
    let etiquette = titre.clone();
    let lignes = lignes_triees(&zone);
    let hors_portee = zone.hors_portee;
    view! {
        <section class="ra-section" aria-label=etiquette>
            <h3 class="vs-section-titre">{titre}</h3>
            {(hors_portee > 0).then(|| view! {
                <p class="texte-attenue">{format!("{hors_portee} interne(s) de cette zone sont hors de votre périmètre (comptés, non listés).")}</p>
            })}
            <table class="ui-tableau">
                <caption class="visuellement-cache">"Présents de la zone"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Élève"</th>
                        <th scope="col">"Emplacement"</th>
                        <th scope="col">"État"</th>
                        <th scope="col">"Dernier pointage"</th>
                    </tr>
                </thead>
                <tbody>
                    {lignes.into_iter().map(|l| {
                        let nom = nom_ligne(&l.prenom, &l.nom, l.protege);
                        view! {
                            <tr>
                                <th scope="row">{nom}</th>
                                <td>{emplacement(&l.chambre_code, l.lit_numero)}</td>
                                <td>
                                    <Badge libelle=libelle_etat_present(&l.etat) ton=ton_etat_present(&l.etat)/>
                                    {l.motif_code.clone().map(|m| view! { <span class="texte-attenue">{format!(" ({})", m.replace('_', " "))}</span> })}
                                </td>
                                <td>{l.dernier_pointage_a.map(date_heure_paris).unwrap_or_else(|| "—".into())}</td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </section>
    }
}

#[component]
fn NouvelExercice(batiments: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    if batiments.is_empty() {
        return ().into_any();
    }
    let (batiment, type_exercice, quand, duree, presents, observations) = (
        RwSignal::new(String::new()),
        RwSignal::new("evacuation".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new("4".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreurs = RwSignal::new(Vec::<super::modele_commun::ErreurChamp>::new());
    let erreur_de = move |champ: &'static str| {
        Signal::derive(move || {
            erreurs.with(|e| e.iter().find(|(c, _)| c == champ).map(|(_, m)| m.clone()))
        })
    };
    let mut options = vec![(String::new(), "— choisir —".to_string())];
    options.extend(batiments);
    let types: Vec<(String, String)> = TYPES_EXERCICE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = SaisieExercice {
            batiment: batiment.get_untracked(),
            type_exercice: type_exercice.get_untracked(),
            quand: quand.get_untracked(),
            duree_minutes: duree.get_untracked(),
            presents: presents.get_untracked(),
            observations: observations.get_untracked(),
        };
        match composer_exercice(&saisie) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    session::client().enregistrer_exercice_internat(&corps).await?;
                    observations.try_set(String::new());
                    Ok("Exercice enregistré (ajout seul : une correction remplace la ligne, elle ne l'efface pas).".to_string())
                });
            }
        }
    };
    view! {
        {move || moteur.get().a_etablissement("internat.securite").then(|| view! {
            <section class="ra-section" aria-labelledby="sec-nouvel">
                <h2 id="sec-nouvel" class="vs-section-titre">"Enregistrer un exercice"</h2>
                <form class="ra-formulaire" on:submit=envoyer novalidate aria-label="Enregistrer un exercice">
                    <Selection id="exe-batiment" libelle="Bâtiment" valeur=batiment options=options.clone() requis=true erreur=erreur_de("exe-batiment")/>
                    <Selection id="exe-type" libelle="Type" valeur=type_exercice options=types.clone() requis=true erreur=erreur_de("exe-type")/>
                    <ChampTexte id="exe-quand" libelle="Date et heure (heure de Paris)" valeur=quand genre="datetime-local" requis=true erreur=erreur_de("exe-quand")/>
                    <ChampTexte id="exe-duree" libelle="Durée (minutes)" valeur=duree genre="number" requis=true erreur=erreur_de("exe-duree")/>
                    <ChampTexte id="exe-presents" libelle="Présents comptés (facultatif)" valeur=presents genre="number" erreur=erreur_de("exe-presents")/>
                    <ZoneTexte id="exe-obs" libelle="Observations (facultatif)" valeur=observations erreur=erreur_de("exe-obs")/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer l'exercice"</Bouton>
                </form>
            </section>
        })}
    }
    .into_any()
}

#[component]
fn FicheNuit() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let fiche = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e {
                Some((id, _)) => session::client().fiche_nuit_internat(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="ra-section" aria-labelledby="sec-fiche">
            <h2 id="sec-fiche" class="vs-section-titre">"Fiche de nuit d'un interne"</h2>
            <RechercheEleve
                id="fiche-eleve-q"
                libelle="Rechercher un interne (nom, prénom ou classe)"
                action="Ouvrir la fiche de nuit de"
                on_choisir=Callback::new(move |e| eleve.set(Some(e)))
            />
            {move || match fiche.get() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(f))) => view! { <CorpsFiche fiche=f/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn CorpsFiche(fiche: FicheNuitDto) -> impl IntoView {
    let nom = nom_ligne(&fiche.prenom, &fiche.nom, fiche.protege);
    let lieu = [fiche.batiment_libelle.clone(), fiche.zone_libelle.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    view! {
        <h3 class="vs-section-titre">{nom}</h3>
        <p>{emplacement(&fiche.chambre_code, fiche.lit_numero)}{(!lieu.is_empty()).then(|| format!(" · {lieu}"))}</p>
        <p>{fiche.consigne_sante.clone()}</p>
        {fiche.contacts_masques.then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Aucun numéro n'est affiché par prudence : passez par la direction ou le CPE d'astreinte.".to_string()/>
        })}
        {(!fiche.contacts.is_empty()).then(|| view! {
            <h4>"Numéros à composer"</h4>
            <ul class="jvs-liste">
                {fiche.contacts.iter().map(|c| view! {
                    <li class="jvs-ligne"><span>{c.libelle.clone()}</span><a href=format!("tel:{}", c.numero)>{c.numero.clone()}</a></li>
                }).collect_view()}
            </ul>
        })}
        {(!fiche.ne_pas_laisser_sortir_avec.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Erreur titre=format!("Ne pas laisser sortir avec : {}", fiche.ne_pas_laisser_sortir_avec.iter().map(|i| i.libelle.clone()).collect::<Vec<_>>().join(", "))/>
        })}
    }
}
