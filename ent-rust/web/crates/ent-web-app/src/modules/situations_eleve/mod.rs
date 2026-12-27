//! Situations de vie et suivi administratif d'un élève (socle 4, lots A9 et A10) : assurance scolaire, identifiants
//! des responsables, décès d'un responsable ou de l'élève, désaccord entre les parents (écran du socle 18).
//! Le serveur reste juge de chaque droit.

use ent_types::dossier::ResponsableDto;
use ent_types::dossier_suivi::{AssuranceBody, IdentifiantPersonneBody};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

mod import_identifiants;

fn libelle_systeme(s: &str) -> &'static str {
    match s {
        "siecle_personne" => "SIECLE (personne)",
        "onde_responsable" => "ONDE (responsable)",
        "aaf_jointure" => "Annuaire académique",
        "ancien_logiciel" => "Ancien logiciel",
        _ => "Autre",
    }
}

#[component]
pub fn PageSituations() -> impl IntoView {
    let moteur = use_droits_moteur();
    let saisie = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<Uuid>);
    let resultats = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.chars().count() < 2 {
                return Ok(Vec::new());
            }
            let filtre = ent_web_api::FiltreListeEleves {
                q,
                limite: 10,
                ..Default::default()
            };
            session::client()
                .eleves_liste(&filtre)
                .await
                .map(|l| l.eleves)
        }
    });
    view! {
        <Title text="Situations et assurance"/>
        <EnTetePage
            titre="Situations et assurance".to_string()
            sous_titre="Choisissez un élève.".to_string()
        />
        <ChampTexte id="situation-recherche" libelle="Nom de l'élève" genre="search" valeur=saisie/>
        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
            choisi.set(None);
            recherche.set(saisie.get_untracked().trim().to_string());
        })>
            "Chercher"
        </Bouton>
        {move || match resultats.get() {
            None => view! { <Squelette lignes=2 libelle="Recherche…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultats.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="ui-aide">{move || if recherche.get().is_empty() { "" } else { "Aucun élève trouvé." }}</p>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|e| {
                        let id = e.id;
                        let nom = format!("{} {}", e.prenom, e.nom);
                        view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{nom.clone()}</span>
                                    <span class="ui-liste__detail">{e.classe.unwrap_or_default()}</span>
                                </div>
                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                    libelle_accessible=format!("Choisir {nom}")
                                    on_click=Callback::new(move |_| choisi.set(Some(id)))>
                                    "Choisir"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || choisi.get().map(|e| view! { <Situation eleve=e/> })}
        <Show when=move || moteur.with(|d| d.a("personnes.identifiants.gerer") || d.a("eleves.identifiants.gerer"))>
            <import_identifiants::ImportIdentifiants/>
        </Show>
    }
}

#[component]
fn Situation(eleve: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().fiche_dossier(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| fiche.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la fiche…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/>
            }.into_any(),
            Some(Ok(f)) => {
                let nom = format!("{} {}", f.prenom, f.nom);
                view! {
                    <h2>{nom.clone()}</h2>
                    <Assurance eleve=eleve/>
                    <section class="ui-carte" aria-label="Responsables">
                        <h3>"Responsables"</h3>
                        {f.responsables.is_empty().then(|| view! { <EtatVide titre="Aucun responsable visible"/> })}
                        {f.responsables.into_iter()
                            .map(|r| view! { <Responsable responsable=r ecriture=ecriture/> })
                            .collect_view()}
                    </section>
                    <section class="ui-carte" aria-label="Désaccord entre les parents">
                        <h3>"Désaccord entre les parents"</h3>
                        <p><a href=format!("/web/frm/desaccords/{eleve}")>"Déclarer ou lever un désaccord"</a></p>
                    </section>
                    <DecesEleve eleve=eleve nom=nom ecriture=ecriture/>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Assurance(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().assurances_eleve(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let assureur = RwSignal::new(String::new());
    let contrat = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let civile = RwSignal::new(true);
    let accident = RwSignal::new(false);
    let erreur = RwSignal::new(None::<&'static str>);
    let enregistrer = Callback::new(move |_| {
        let (Ok(debut), Ok(fin)) = (
            du.get_untracked().parse::<chrono::NaiveDate>(),
            au.get_untracked().parse::<chrono::NaiveDate>(),
        ) else {
            erreur.set(Some("Indiquez les dates de validité."));
            return;
        };
        let mut garanties = Vec::new();
        if civile.get_untracked() {
            garanties.push("responsabilite_civile".to_string());
        }
        if accident.get_untracked() {
            garanties.push("individuelle_accident".to_string());
        }
        erreur.set(None);
        let corps = AssuranceBody {
            assureur: assureur.get_untracked(),
            numero_contrat: Some(contrat.get_untracked()).filter(|c| !c.trim().is_empty()),
            garanties,
            du: debut,
            au: fin,
        };
        ecriture.lancer(async move {
            session::client()
                .enregistrer_assurance(eleve, &corps)
                .await
                .map(|()| "Assurance enregistrée.".to_string())
        });
    });
    view! {
        <section class="ui-carte" aria-label="Assurance scolaire">
            <h3>"Assurance scolaire"</h3>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement de l'assurance…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune attestation enregistrée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|a| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{a.assureur}</span>
                                    <span class="ui-liste__detail">{format!(
                                        "du {} au {} {}",
                                        a.du.format("%d/%m/%Y"),
                                        a.au.format("%d/%m/%Y"),
                                        a.numero_contrat.unwrap_or_default()
                                    )}</span>
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="assurance-assureur" libelle="Assureur" valeur=assureur requis=true/>
            <ChampTexte id="assurance-contrat" libelle="Numéro de contrat" valeur=contrat/>
            <ChampTexte id="assurance-du" libelle="Valable du" genre="date" valeur=du requis=true/>
            <ChampTexte id="assurance-au" libelle="au" genre="date" valeur=au requis=true/>
            <Case id="assurance-civile" libelle="Responsabilité civile" coche=civile/>
            <Case id="assurance-accident" libelle="Individuelle accident" coche=accident/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=enregistrer>
                "Enregistrer l'attestation"
            </Bouton>
        </section>
    }
}

#[component]
fn Responsable(responsable: ResponsableDto, ecriture: Ecriture) -> impl IntoView {
    let lien = responsable.lien_id;
    let personne = responsable.personne.id;
    let nom = format!(
        "{} {}",
        responsable.personne.prenom.clone().unwrap_or_default(),
        responsable.personne.nom
    );
    let ouvert = RwSignal::new(false);
    let cesser = RwSignal::new(false);
    let clore = RwSignal::new(false);
    view! {
        <div class="ui-liste__principal">
            <h4>{format!("{nom} ({})", responsable.lien)}</h4>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                libelle_accessible=format!("Identifiants de {nom}")
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                "Identifiants officiels"
            </Bouton>
            <Show when=move || ouvert.get()>
                <Identifiants personne=personne/>
            </Show>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                libelle_accessible=format!("Décès de {nom} : cesser tout envoi")
                on_click=Callback::new(move |_| cesser.set(true))>
                "Décès : cesser tout envoi"
            </Bouton>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                libelle_accessible=format!("Clore le lien de {nom} avec cet élève")
                on_click=Callback::new(move |_| clore.set(true))>
                "Clore le lien avec cet élève"
            </Bouton>
            <Confirmation ouvert=cesser id=format!("cesser-{lien}")
                titre=format!("Ne plus rien envoyer à {nom} ?")
                message="Aucun message automatique ne partira plus vers cette personne. Réservé à la direction. Clôturez ensuite son lien avec chacun de ses enfants."
                libelle_confirmer="Cesser tout envoi" danger=true
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client()
                            .definir_ne_pas_solliciter(personne, true, Some("décès".to_string()))
                            .await
                            .map(|()| "Plus aucun envoi vers cette personne.".to_string())
                    });
                })/>
            <Confirmation ouvert=clore id=format!("clore-lien-{lien}")
                titre=format!("Clore le lien de {nom} ?")
                message="Le lien avec cet élève se termine aujourd'hui : plus aucun accès ni envoi à son sujet."
                libelle_confirmer="Clore le lien" danger=true
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client()
                            .clore_lien_responsable(lien)
                            .await
                            .map(|()| "Lien clos.".to_string())
                    });
                })/>
        </div>
    }
}

#[component]
fn Identifiants(personne: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().identifiants_personne(personne).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let systeme = RwSignal::new("siecle_personne".to_string());
    let valeur = RwSignal::new(String::new());
    let options: Vec<(String, String)> = [
        "siecle_personne",
        "onde_responsable",
        "aaf_jointure",
        "ancien_logiciel",
    ]
    .iter()
    .map(|s| (s.to_string(), libelle_systeme(s).to_string()))
    .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des identifiants…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|i| {
                        let id = i.id;
                        let texte = format!("{} : {}", libelle_systeme(&i.systeme), i.valeur);
                        view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__principal">{texte.clone()}</span>
                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                    libelle_accessible=format!("Retirer {texte}")
                                    desactive=Signal::derive(move || ecriture.en_cours.get())
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client()
                                                .revoquer_identifiant_personne(id)
                                                .await
                                                .map(|()| "Identifiant retiré.".to_string())
                                        });
                                    })>
                                    "Retirer"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <Selection id=format!("systeme-{personne}") libelle="Système" valeur=systeme options=options/>
        <ChampTexte id=format!("valeur-{personne}") libelle="Identifiant" valeur=valeur/>
        <Bouton variante=Variante::Secondaire taille=Taille::Compacte
            desactive=Signal::derive(move || ecriture.en_cours.get())
            on_click=Callback::new(move |_| {
                let corps = IdentifiantPersonneBody {
                    systeme: systeme.get_untracked(),
                    valeur: valeur.get_untracked(),
                };
                ecriture.lancer(async move {
                    session::client()
                        .ajouter_identifiant_personne(personne, &corps)
                        .await
                        .map(|()| "Identifiant ajouté.".to_string())
                });
            })>
            "Ajouter l'identifiant"
        </Bouton>
    }
}

#[component]
fn DecesEleve(eleve: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let erreur = RwSignal::new(None::<&'static str>);
    view! {
        <section class="ui-carte" aria-label="Décès de l'élève">
            <h3>"Décès de l'élève"</h3>
            <p class="ui-aide">"Met fin à sa scolarité. Vérifiez l'élève avant de confirmer."</p>
            <ChampTexte id="deces-date" libelle="Date du décès" genre="date" valeur=date/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| {
                    if date.get_untracked().parse::<chrono::NaiveDate>().is_err() {
                        erreur.set(Some("Indiquez la date."));
                    } else {
                        erreur.set(None);
                        confirmer.set(true);
                    }
                })>
                "Enregistrer le décès"
            </Bouton>
            <Confirmation ouvert=confirmer id="confirmer-deces"
                titre=format!("Enregistrer le décès de {nom} ?")
                message="Sa scolarité sera close. Vérifiez la date et l'élève."
                libelle_confirmer="Enregistrer le décès" danger=true
                on_confirmer=Callback::new(move |_| {
                    if let Ok(d) = date.get_untracked().parse::<chrono::NaiveDate>() {
                        ecriture.lancer(async move {
                            session::client()
                                .enregistrer_deces_eleve(eleve, d)
                                .await
                                .map(|()| "Décès enregistré.".to_string())
                        });
                    }
                })/>
        </section>
    }
}
