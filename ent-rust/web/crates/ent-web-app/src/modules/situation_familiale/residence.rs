//! Résidence de l'élève : foyer du jour, résidence alternée et son rythme, échanges ponctuels.

use ent_types::dossier::ResponsableDto;
use ent_types::dossier_foyers::{CreerFoyerBody, ExceptionResidenceBody, ResidenceEleveDto};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::membres::Membres;
use super::modele::{
    date_obligatoire, libelle, nom_responsable, options, periodes, phrase_rythme, residence,
    SaisieResidence, FONDEMENTS_RESIDENCE, MODES_RESIDENCE, MOTIFS_TEMPORAIRE,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// `(identifiant du foyer, libellé)` des foyers des responsables.
pub(super) fn foyers(responsables: &[ResponsableDto]) -> Vec<(String, String)> {
    let mut v: Vec<(Uuid, Option<String>, Vec<String>)> = Vec::new();
    for r in responsables {
        let Some(f) = r.foyer_id else { continue };
        match v.iter_mut().find(|x| x.0 == f) {
            Some(x) => x.2.push(nom_responsable(r)),
            None => v.push((f, r.foyer_libelle.clone(), vec![nom_responsable(r)])),
        }
    }
    v.into_iter()
        .map(|(f, l, noms)| {
            let libelle = l
                .filter(|l| !l.trim().is_empty())
                .unwrap_or_else(|| format!("Foyer de {}", noms.join(" et ")));
            (f.to_string(), libelle)
        })
        .collect()
}

fn nom_foyer(liste: &[(String, String)], id: Uuid) -> String {
    let id = id.to_string();
    liste
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| "Autre foyer".into())
}

#[component]
pub fn Residence(
    eleve: Uuid,
    responsables: Vec<ResponsableDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lu = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().fam_residence(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // Un foyer créé change les responsables : la page entière se relit.
    let ecriture_foyer = Ecriture::nouveau(recharger);
    let moteur = use_droits_moteur();
    let foyers = StoredValue::new(foyers(&responsables));
    let sans_foyer: Vec<(Uuid, String)> = responsables
        .iter()
        .filter(|r| r.foyer_id.is_none())
        .map(|r| (r.personne.id, nom_responsable(r)))
        .collect();
    let sans_foyer = StoredValue::new(sans_foyer);
    let tous = StoredValue::new(
        responsables
            .iter()
            .map(|r| (r.personne.id, nom_responsable(r)))
            .collect::<Vec<_>>(),
    );
    view! {
        <section class="classe-section" aria-labelledby="sf-residence">
            <h2 id="sf-residence">"Résidence de l'élève"</h2>
            <RetourEcriture ecriture=ecriture/>
            <RetourEcriture ecriture=ecriture_foyer/>
            {move || match lu.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la résidence…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! {
                    <Etat eleve=eleve d=d foyers=foyers.get_value() ecriture=ecriture/>
                }.into_any(),
            }}
            <Show when=move || moteur.with(|d| d.a("personnes.gerer"))>
                {move || sans_foyer.get_value().into_iter().map(|(personne, nom)| view! {
                    <Bouton variante=Variante::Secondaire
                        en_cours=Signal::derive(move || ecriture_foyer.en_cours.get())
                        on_click=Callback::new(move |_| {
                            let body = CreerFoyerBody { membres: vec![personne], ..Default::default() };
                            ecriture_foyer.lancer(async move {
                                session::client().fam_creer_foyer(&body).await?;
                                Ok("Foyer créé.".to_string())
                            });
                        })>
                        {format!("Créer le foyer de {nom}")}
                    </Bouton>
                }).collect_view()}
                <Definir eleve=eleve foyers=foyers.get_value() ecriture=ecriture/>
                <Membres foyers=foyers.get_value() personnes=tous.get_value() recharger=recharger/>
            </Show>
        </section>
    }
}

#[component]
fn Etat(
    eleve: Uuid,
    d: ResidenceEleveDto,
    foyers: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let auj = match d.aujourdhui.resultat.as_str() {
        "un" => d
            .aujourdhui
            .foyers
            .first()
            .map(|f| format!("Ce soir : {}.", nom_foyer(&foyers, *f)))
            .unwrap_or_default(),
        "plusieurs" => "Ce soir : impossible à dire, joindre tous les responsables.".to_string(),
        _ => "Aucune résidence connue pour aujourd'hui.".to_string(),
    };
    let apercu: Vec<String> = periodes(&d.apercu)
        .into_iter()
        .map(|p| {
            let ou = if p.foyers.is_empty() {
                "résidence inconnue".to_string()
            } else {
                p.foyers
                    .iter()
                    .map(|f| nom_foyer(&foyers, *f))
                    .collect::<Vec<_>>()
                    .join(" ou ")
            };
            format!(
                "du {} au {} : {ou}",
                p.du.format("%d/%m"),
                p.au.format("%d/%m")
            )
        })
        .collect();
    let jour = aujourdhui();
    let residences: Vec<_> = d
        .residences
        .into_iter()
        .map(|r| {
            let mut ligne = format!(
                "{} : {} · depuis le {}",
                nom_foyer(&foyers, r.foyer_id),
                libelle(&MODES_RESIDENCE, &r.mode),
                r.du.format("%d/%m/%Y")
            );
            if let Some(a) = r.au {
                ligne.push_str(&format!(" jusqu'au {}", a.format("%d/%m/%Y")));
            }
            if let Some(x) = &r.rythme {
                ligne.push_str(&format!(" · {}", phrase_rythme(x)));
            }
            let ouverte = r.au.is_none_or(|a| a >= jour);
            (r.id, ligne, ouverte)
        })
        .collect();
    let exceptions: Vec<_> = d
        .exceptions
        .into_iter()
        .map(|x| {
            let ligne = format!(
                "{} du {} au {} ({})",
                nom_foyer(&foyers, x.foyer_id),
                x.du.format("%d/%m/%Y"),
                x.au.format("%d/%m/%Y"),
                match x.statut.as_str() {
                    "active" => "en vigueur",
                    "contestee" => "contestée",
                    "annulee" => "annulée",
                    autre => autre,
                }
            );
            (x.id, ligne, x.statut)
        })
        .collect();
    view! {
        <p>{auj}</p>
        {(!apercu.is_empty()).then(|| view! {
            <h3>"Quatre prochaines semaines"</h3>
            <ul>{apercu.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
        })}
        <h3>"Résidences"</h3>
        {residences.is_empty().then(|| view! { <p class="texte-attenue">"Aucune résidence enregistrée."</p> })}
        <ul class="ui-liste">
            {residences.into_iter().map(|(id, ligne, ouverte)| view! {
                <li class="ui-liste__element">
                    <span class="ui-liste__principal">{ligne.clone()}</span>
                    {ouverte.then(|| {
                        let acces = format!("Terminer aujourd'hui : {ligne}");
                        view! {
                            <Show when=move || moteur.with(|d| d.a("personnes.gerer"))>
                                <Bouton variante=Variante::Discret libelle_accessible=acces.clone()
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().fam_fermer_residence(eleve, id, aujourdhui()).await?;
                                            Ok("Résidence terminée ce jour.".to_string())
                                        });
                                    })>"Terminer aujourd'hui"</Bouton>
                            </Show>
                        }
                    })}
                </li>
            }).collect_view()}
        </ul>
        <h3>"Échanges ponctuels de garde"</h3>
        {exceptions.is_empty().then(|| view! { <p class="texte-attenue">"Aucun échange déclaré."</p> })}
        <ul class="ui-liste">
            {exceptions.into_iter().map(|(id, ligne, statut)| {
                let active = statut != "annulee";
                let contestable = statut == "active";
                let (contester, annuler) = (format!("Contester : {ligne}"), format!("Annuler : {ligne}"));
                view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__principal">{ligne.clone()}</span>
                        {active.then(|| view! {
                            <Show when=move || moteur.with(|d| d.a("personnes.gerer"))>
                                {contestable.then(|| view! {
                                    <Bouton variante=Variante::Discret libelle_accessible=contester.clone()
                                        on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().fam_changer_exception(eleve, id, true).await?;
                                                Ok("Échange marqué comme contesté.".to_string())
                                            });
                                        })>"Contesté"</Bouton>
                                })}
                                <Bouton variante=Variante::Discret libelle_accessible=annuler.clone()
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().fam_changer_exception(eleve, id, false).await?;
                                            Ok("Échange annulé.".to_string())
                                        });
                                    })>"Annuler l'échange"</Bouton>
                            </Show>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Definir(eleve: Uuid, foyers: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let champ = |v: &str| RwSignal::new(v.to_string());
    let (foyer, mode, du, au) = (champ(""), champ(""), champ(""), champ(""));
    let (fondement, motif_temporaire, rythme) = (champ(""), champ(""), champ("semaines"));
    let (cycle, rang, reference) = (champ("2"), champ("1"), champ(""));
    let (bascule, jours) = (champ("lundi"), champ(""));
    let (ex_foyer, ex_du, ex_au) = (champ(""), champ(""), champ(""));
    let erreur = RwSignal::new(None::<String>);
    let erreur_ex = RwSignal::new(None::<String>);
    let definir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let saisie = SaisieResidence {
            foyer: foyer.get_untracked(),
            mode: mode.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
            fondement: fondement.get_untracked(),
            motif_temporaire: motif_temporaire.get_untracked(),
            rythme: rythme.get_untracked(),
            cycle: cycle.get_untracked(),
            rang: rang.get_untracked(),
            reference: reference.get_untracked(),
            bascule: bascule.get_untracked(),
            jours: jours.get_untracked(),
        };
        match residence(&saisie) {
            Ok(body) => ecriture.lancer(async move {
                session::client()
                    .fam_definir_residence(eleve, &body)
                    .await?;
                Ok("Résidence enregistrée.".to_string())
            }),
            Err(m) => erreur.set(Some(m)),
        }
    };
    let echanger = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur_ex.set(None);
        let lu = Uuid::parse_str(&ex_foyer.get_untracked())
            .map_err(|_| "Choisissez le foyer.".to_string())
            .and_then(|foyer_id| -> Result<ExceptionResidenceBody, String> {
                Ok(ExceptionResidenceBody {
                    foyer_id,
                    du: date_obligatoire(&ex_du.get_untracked(), "la date de début")?,
                    au: date_obligatoire(&ex_au.get_untracked(), "la date de fin")?,
                })
            });
        match lu {
            Ok(body) => ecriture.lancer(async move {
                session::client()
                    .fam_declarer_exception(eleve, &body)
                    .await?;
                Ok("Échange de garde enregistré.".to_string())
            }),
            Err(m) => erreur_ex.set(Some(m)),
        }
    };
    let mut liste = vec![(String::new(), "Choisir…".to_string())];
    liste.extend(foyers);
    let liste_ex = liste.clone();
    view! {
        <h3>"Ajouter une résidence"</h3>
        <form class="pile" on:submit=definir novalidate>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Selection id="res-foyer" libelle="Foyer" valeur=foyer options=liste/>
            <Selection id="res-mode" libelle="Type de résidence" valeur=mode options=options("Choisir…", &MODES_RESIDENCE)/>
            <Show when=move || mode.get() == "alternee">
                <Selection id="res-rythme" libelle="Rythme" valeur=rythme options=vec![
                    ("semaines".to_string(), "Par semaines".to_string()),
                    ("jours".to_string(), "Par jours".to_string()),
                    ("libre".to_string(), "Libre".to_string()),
                ]/>
                <Show when=move || rythme.get() != "libre">
                    <ChampTexte id="res-cycle" libelle="Longueur du cycle" valeur=cycle inputmode="numeric"/>
                    <ChampTexte id="res-ref" libelle="Date de référence (début du cycle)" valeur=reference genre="date"/>
                </Show>
                <Show when=move || rythme.get() == "semaines">
                    <ChampTexte id="res-rang" libelle="Semaine du cycle passée dans ce foyer" valeur=rang inputmode="numeric"/>
                    <Selection id="res-bascule" libelle="Changement de foyer" valeur=bascule options=vec![
                        ("lundi".to_string(), "Le lundi".to_string()),
                        ("vendredi_soir".to_string(), "Le vendredi soir".to_string()),
                    ]/>
                </Show>
                <Show when=move || rythme.get() == "jours">
                    <ChampTexte id="res-jours" libelle="Jours du cycle passés dans ce foyer (ex. 1,2,8)" valeur=jours/>
                </Show>
            </Show>
            <Show when=move || mode.get() == "temporaire">
                <Selection id="res-motif" libelle="Motif" valeur=motif_temporaire options=options("Choisir…", &MOTIFS_TEMPORAIRE)/>
            </Show>
            <ChampTexte id="res-du" libelle="À partir du" valeur=du genre="date"/>
            <ChampTexte id="res-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
            <Selection id="res-fondement" libelle="Fondement" valeur=fondement options=options("Choisir…", &FONDEMENTS_RESIDENCE)/>
            <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer la résidence"</Bouton>
        </form>
        <h3>"Déclarer un échange ponctuel"</h3>
        <form class="pile" on:submit=echanger novalidate>
            {move || erreur_ex.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Selection id="ex-foyer" libelle="Foyer qui accueille l'élève" valeur=ex_foyer options=liste_ex/>
            <ChampTexte id="ex-du" libelle="Du" valeur=ex_du genre="date"/>
            <ChampTexte id="ex-au" libelle="Au" valeur=ex_au genre="date"/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer l'échange"</Bouton>
        </form>
    }
}
