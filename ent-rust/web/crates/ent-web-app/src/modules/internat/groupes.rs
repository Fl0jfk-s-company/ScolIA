//! **Sorties de groupe** (socle 41, lot I4) : liste et création d'un brouillon (`/web/internat/groupes`), puis une
//! sortie (`/web/internat/groupes/:id`) : soumission, décision de la direction, annulation, invitations, appels de départ
//! et de retour, clôture. Chaque geste qui engage (soumettre, décider, annuler, partir, rentrer, clore) demande une
//! confirmation. Le serveur décide des droits, des accords des titulaires et de l'encadrement.

use crate::composants_metier::personnes_recuperation::SelecteurTitulaire;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use chrono::Duration;
use ent_types::internat_vie::{
    AnnulationGroupeDto, AppelGroupeDto, ClotureGroupeDto, DecisionGroupeDto, ElevesAjoutDto,
    ResultatRelanceDto, SortieGroupeDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

use super::confirme::BoutonConfirme;
use super::modele_demandes::{nom_eleve, quand};
use super::modele_groupes::{
    composer_accord_hors_ligne, composer_groupe, eleves_a_pointer, en_options, gestes_groupe,
    libelle_etat_participant, libelle_statut_groupe, resume_resultats, ton_etat_participant,
    ton_statut_groupe, BILANS, CANAUX_ACCORD, MOTIFS_ANNULATION, MOTIFS_REFUS,
};

/// Adresse d'une sortie de groupe.
pub fn adresse_groupe(id: Uuid) -> String {
    format!("/web/internat/groupes/{id}")
}

#[component]
pub fn PageGroupesInternat() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let preparation = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_preparation_groupe().await }
    });
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let j = aujourdhui();
            session::client()
                .internat_groupes(j - Duration::days(30), j + Duration::days(120))
                .await
        }
    });
    view! {
        <Title text="Internat : sorties de groupe"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Sorties de groupe".to_string()
            sous_titre="Du mois dernier aux quatre prochains mois. Un brouillon se prépare, se soumet, puis la direction décide.".to_string()
        />
        {move || match preparation.get() {
            Some(Ok(p)) if p.peut_preparer => view! {
                <FormGroupe version=version/>
                {p.peut_regler.then(|| view! { <ReglageProfesseurs autorise=p.professeurs_peuvent_creer version=version/> })}
            }.into_any(),
            Some(Ok(_)) => view! { <p class="texte-attenue">"La préparation des sorties est réservée à l'internat (l'établissement peut l'ouvrir aux professeurs)."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| preparation.refetch())/> }.into_any(),
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
        }}
        <section class="classe-section" aria-labelledby="gr-liste">
            <h2 id="gr-liste">"Les sorties"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune sortie sur la période."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|g| {
                            let href = adresse_groupe(g.id);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{g.titre}</span>
                                        <span class="ui-liste__detail">{format!("{} · {}", g.lieu, quand(g.debut))}</span>
                                        <span class="ui-liste__detail">
                                            <Badge libelle=libelle_statut_groupe(&g.statut) ton=ton_statut_groupe(&g.statut)/>
                                        </span>
                                        <span class="ui-liste__detail">
                                            {format!("{} participant(s), {} autorisé(s), {} en attente", g.nb_participants, g.nb_autorises, g.nb_en_attente)}
                                        </span>
                                    </div>
                                    <div class="ui-liste__actions">
                                        <LienBouton href=href variante=Variante::Secondaire>"Ouvrir"</LienBouton>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Réglage d'établissement : les professeurs peuvent préparer des sorties d'internes (ils ne gèrent que les leurs).
#[component]
fn ReglageProfesseurs(autorise: bool, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="classe-section" aria-labelledby="gr-reg">
            <h2 id="gr-reg">"Professeurs"</h2>
            <p class="texte-attenue">
                {if autorise {
                    "Les professeurs peuvent préparer des sorties d'internes. Chacun ne gère que les siennes ; la direction décide."
                } else {
                    "Seule l'équipe de l'internat prépare des sorties."
                }}
            </p>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().internat_regler_groupes(!autorise).await?;
                    Ok("Réglage enregistré.".to_string())
                }))>
                {if autorise { "Réserver à l'internat" } else { "Ouvrir aux professeurs" }}
            </Bouton>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn FormGroupe(version: RwSignal<u32>) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let (d1, h1, d2, h2) = (
        RwSignal::new(String::new()),
        RwSignal::new("14:00".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new("17:00".to_string()),
    );
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        titre.set(String::new());
        lieu.set(String::new());
        version.update(|v| *v += 1);
    }));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_groupe(
            &titre.get_untracked(),
            &lieu.get_untracked(),
            &d1.get_untracked(),
            &h1.get_untracked(),
            &d2.get_untracked(),
            &h2.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().internat_creer_groupe(&s).await?;
                    Ok("Brouillon créé : invitez les élèves, puis soumettez-le.".to_string())
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="gr-nouv">
            <h2 id="gr-nouv">"Préparer une sortie"</h2>
            <form on:submit=envoyer novalidate=true>
                <ChampTexte id="gr-titre" libelle="Titre" valeur=titre requis=true/>
                <ChampTexte id="gr-lieu" libelle="Lieu" valeur=lieu requis=true/>
                <ChampTexte id="gr-d1" libelle="Départ : date" valeur=d1 genre="date" requis=true/>
                <ChampTexte id="gr-h1" libelle="Départ : heure (HH:MM)" valeur=h1 requis=true/>
                <ChampTexte id="gr-d2" libelle="Retour : date" valeur=d2 genre="date" requis=true/>
                <ChampTexte id="gr-h2" libelle="Retour : heure (HH:MM)" valeur=h2 requis=true/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Créer le brouillon"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
pub fn PageGroupeInternat() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async move {
            match id() {
                Some(i) => session::client().internat_groupe(i).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    view! {
        <Title text="Sortie de groupe"/>
        {move || match vue.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la sortie…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Sortie introuvable" message="Elle n'existe pas, ou vous n'y avez pas accès.">
                    <LienBouton href="/web/internat/groupes".to_string() variante=Variante::Secondaire>"Retour aux sorties"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            Some(Ok(g)) => view! { <VueGroupe g=g version=version/> }.into_any(),
        }}
    }
}

#[component]
fn VueGroupe(g: SortieGroupeDto, version: RwSignal<u32>) -> impl IntoView {
    let id = g.id;
    let gestes = gestes_groupe(&g.statut);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let motif_refus = RwSignal::new("securite".to_string());
    let motif_annul = RwSignal::new("meteo".to_string());
    let bilan = RwSignal::new("sans_incident".to_string());
    let partants = eleves_a_pointer(&g, true);
    let rentrants = eleves_a_pointer(&g, false);
    let desactive = Signal::derive(move || ecriture.en_cours.get());
    view! {
        <EnTetePage
            surtitre="Internat".to_string()
            titre=g.titre.clone()
            sous_titre=format!("{} · du {} au {}", g.lieu, quand(g.debut), quand(g.fin))
        />
        <p><Badge libelle=libelle_statut_groupe(&g.statut) ton=ton_statut_groupe(&g.statut)/></p>
        {g.decision_motif_code.clone().map(|m| view! { <p class="texte-attenue">{format!("Motif de la décision : {m}")}</p> })}
        {g.annule_motif_code.clone().map(|m| view! { <p class="texte-attenue">{format!("Motif de l'annulation : {m}")}</p> })}
        {g.bilan_code.clone().map(|m| view! { <p class="texte-attenue">{format!("Bilan : {m}")}</p> })}
        <RetourEcriture ecriture=ecriture/>

        <section class="classe-section" aria-labelledby="gv-gestes">
            <h2 id="gv-gestes">"Suites"</h2>
            {gestes.soumettre.then(|| view! {
                <BoutonConfirme id="gv-soumettre" libelle="Soumettre à la direction" titre="Soumettre la sortie"
                    message="Après la soumission, les horaires ne changent plus. Continuer ?" desactive=desactive
                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().internat_soumettre_groupe(id).await?;
                        Ok("Sortie soumise.".to_string())
                    }))/>
            })}
            {gestes.decider.then(|| view! {
                <div role="group" aria-label="Décision de la direction">
                    <BoutonConfirme id="gv-accepter" libelle="Accepter la sortie" titre="Accepter la sortie"
                        message="La sortie sera acceptée : les titulaires seront sollicités. Continuer ?" desactive=desactive
                        on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                            let d = DecisionGroupeDto { accepte: true, motif_code: None };
                            session::client().internat_decider_groupe(id, &d).await?;
                            Ok("Sortie acceptée.".to_string())
                        }))/>
                    <Selection id="gv-motif-refus" libelle="Motif d'un refus" valeur=motif_refus options=en_options(&MOTIFS_REFUS)/>
                    <BoutonConfirme id="gv-refuser" libelle="Refuser la sortie" titre="Refuser la sortie" danger=true
                        message="La sortie sera refusée avec le motif choisi. Continuer ?" desactive=desactive
                        on_confirmer=Callback::new(move |_| {
                            let motif = motif_refus.get_untracked();
                            ecriture.lancer(async move {
                                let d = DecisionGroupeDto { accepte: false, motif_code: Some(motif) };
                                session::client().internat_decider_groupe(id, &d).await?;
                                Ok("Sortie refusée.".to_string())
                            });
                        })/>
                </div>
            })}
            {gestes.appels.then(|| {
                let (p, r) = (partants.clone(), rentrants.clone());
                let (np, nr) = (p.len(), r.len());
                view! {
                    <div role="group" aria-label="Appels">
                        <BoutonConfirme id="gv-depart" libelle="Appel de départ" titre="Appel de départ"
                            message=format!("{np} élève(s) autorisé(s) seront pointés partis. Continuer ?") desactive=desactive
                            on_confirmer=Callback::new(move |_| {
                                let a = AppelGroupeDto { eleves: p.clone(), encadrants_presents: Vec::new() };
                                ecriture.lancer(async move {
                                    let r = session::client().internat_depart_groupe(id, &a).await?;
                                    Ok(resume_resultats(&r))
                                });
                            })/>
                        <BoutonConfirme id="gv-retour" libelle="Appel de retour" titre="Appel de retour"
                            message=format!("{nr} élève(s) partis seront pointés rentrés. Continuer ?") desactive=desactive
                            on_confirmer=Callback::new(move |_| {
                                let a = AppelGroupeDto { eleves: r.clone(), encadrants_presents: Vec::new() };
                                ecriture.lancer(async move {
                                    let r = session::client().internat_retour_groupe(id, &a).await?;
                                    Ok(resume_resultats(&r))
                                });
                            })/>
                    </div>
                }
            })}
            {gestes.clore.then(|| view! {
                <div role="group" aria-label="Clôture">
                    <Selection id="gv-bilan" libelle="Bilan" valeur=bilan options=en_options(&BILANS)/>
                    <BoutonConfirme id="gv-clore" libelle="Clore la sortie" titre="Clore la sortie"
                        message="La sortie sera close avec le bilan choisi. Continuer ?" desactive=desactive
                        on_confirmer=Callback::new(move |_| {
                            let b = bilan.get_untracked();
                            ecriture.lancer(async move {
                                let c = ClotureGroupeDto { bilan_code: b };
                                session::client().internat_clore_groupe(id, &c).await?;
                                Ok("Sortie close.".to_string())
                            });
                        })/>
                </div>
            })}
            {gestes.annuler.then(|| view! {
                <div role="group" aria-label="Annulation">
                    <Selection id="gv-motif-annul" libelle="Motif d'annulation" valeur=motif_annul options=en_options(&MOTIFS_ANNULATION)/>
                    <BoutonConfirme id="gv-annuler" libelle="Annuler la sortie" titre="Annuler la sortie" danger=true
                        message="La sortie sera annulée et les familles prévenues. Continuer ?" desactive=desactive
                        on_confirmer=Callback::new(move |_| {
                            let m = motif_annul.get_untracked();
                            ecriture.lancer(async move {
                                let a = AnnulationGroupeDto { motif_code: m };
                                session::client().internat_annuler_groupe(id, &a).await?;
                                Ok("Sortie annulée.".to_string())
                            });
                        })/>
                </div>
            })}
            {(!(gestes.soumettre || gestes.decider || gestes.appels || gestes.annuler)).then(|| view! {
                <p class="texte-attenue">"Plus aucun geste n'est possible sur cette sortie."</p>
            })}
        </section>

        {matches!(g.statut.as_str(), "soumise" | "acceptee").then(|| {
            let sans_reponse = g.participants.iter().filter(|p| p.etat == "en_attente").count();
            let soumise = g.statut == "soumise";
            view! {
                <section class="classe-section" aria-labelledby="gv-rel">
                    <h2 id="gv-rel">"Relances"</h2>
                    <p class="texte-attenue">{format!("{sans_reponse} élève(s) sans réponse. Les familles sont aussi rappelées automatiquement deux jours avant.")}</p>
                    {(sans_reponse > 0).then(|| view! {
                        <Bouton variante=Variante::Secondaire desactive=desactive
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let r = session::client().internat_relancer_groupe(id, "familles").await?;
                                Ok(resume_relance(&r))
                            }))>
                            "Relancer les familles"
                        </Bouton>
                    })}
                    {soumise.then(|| view! {
                        <Bouton variante=Variante::Secondaire desactive=desactive
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let r = session::client().internat_relancer_groupe(id, "direction").await?;
                                Ok(if r.destinataires == 0 { "La direction a déjà été relancée aujourd'hui.".to_string() }
                                   else { "La direction a été relancée.".to_string() })
                            }))>
                            "Relancer la direction"
                        </Bouton>
                    })}
                </section>
            }
        })}

        {gestes.inviter.then(|| view! {
            <section class="classe-section" aria-labelledby="gv-acc">
                <h2 id="gv-acc">{format!("Accompagnateurs ({})", g.encadrants.len())}</h2>
                <RecherchePersonnel id="gv-acc-rech" libelle="Ajouter un accompagnateur" action="Ajouter"
                    on_choisir=Callback::new(move |(user, nom): (Uuid, String)| ecriture.lancer(async move {
                        session::client().internat_ajouter_accompagnateur(id, user).await?;
                        Ok(format!("{nom} accompagne la sortie."))
                    }))/>
                <RecherchePersonnel id="gv-acc-retrait" libelle="Retirer un accompagnateur" action="Retirer"
                    on_choisir=Callback::new(move |(user, nom): (Uuid, String)| ecriture.lancer(async move {
                        session::client().internat_retirer_accompagnateur(id, user).await?;
                        Ok(format!("{nom} n'accompagne plus la sortie."))
                    }))/>
            </section>
        })}

        {gestes.appels.then(|| view! { <Remplacement id=id ecriture=ecriture/> })}

        {gestes.inviter.then(|| view! {
            <InviterEleves id=id ecriture=ecriture
                deja={g.participants.iter().map(|p| p.eleve_id).collect::<Vec<_>>()}/>
        })}

        <section class="classe-section" aria-labelledby="gv-part">
            <h2 id="gv-part">{format!("Participants ({})", g.participants.len())}</h2>
            <ul class="ui-liste">
                {g.participants.iter().map(|p| view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{nom_eleve(&p.prenom, &p.nom, p.protege)}</span>
                            <span class="ui-liste__detail">
                                <Badge libelle=libelle_etat_participant(&p.etat) ton=ton_etat_participant(&p.etat)/>
                            </span>
                            {p.motif.clone().map(|m| view! { <span class="ui-liste__detail">{format!("Motif : {m}")}</span> })}
                        </div>
                        {matches!(p.etat.as_str(), "en_attente" | "invite").then(|| view! {
                            <AccordHorsLigne groupe=id eleve=p.eleve_id ecriture=ecriture/>
                        })}
                        {(gestes.inviter && !matches!(p.etat.as_str(), "parti" | "rentre" | "retire")).then(|| {
                            let eleve = p.eleve_id;
                            view! {
                                <BoutonConfirme id=format!("gv-retirer-{eleve}") libelle="Retirer" titre="Retirer l'élève" danger=true
                                    message="L'élève ne participera plus à cette sortie. Continuer ?".to_string() desactive=desactive
                                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().internat_retirer_eleve(id, eleve).await?;
                                        Ok("Élève retiré de la sortie.".to_string())
                                    }))/>
                            }
                        })}
                        {(gestes.appels && p.etat == "rentre").then(|| {
                            let eleve = p.eleve_id;
                            view! {
                                <BoutonConfirme id=format!("gv-annuler-retour-{eleve}") libelle="Annuler le retour" titre="Annuler le retour"
                                    message="L'élève sera de nouveau noté parti (erreur de pointage). Continuer ?".to_string() desactive=desactive
                                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().internat_annuler_retour(id, eleve, "erreur_pointage").await?;
                                        Ok("Retour annulé.".to_string())
                                    }))/>
                            }
                        })}
                    </li>
                }).collect_view()}
            </ul>
            {(!g.ecartes.is_empty()).then(|| view! {
                <p class="texte-attenue">{format!("{} élève(s) écarté(s) à l'invitation.", g.ecartes.len())}</p>
            })}
        </section>
    }
}

/// Remplacer un accompagnateur pendant la sortie : on choisit celui qui part, puis celui qui arrive.
#[component]
fn Remplacement(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ancien = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section class="classe-section" aria-labelledby="gv-rempl">
            <h2 id="gv-rempl">"Remplacer un accompagnateur"</h2>
            <RecherchePersonnel id="gv-rempl-ancien" libelle="Accompagnateur remplacé" action="Choisir"
                on_choisir=Callback::new(move |v: (Uuid, String)| ancien.set(Some(v)))/>
            {move || ancien.get().map(|(a, nom)| view! {
                <p>{format!("Remplacement de {nom}.")}</p>
                <RecherchePersonnel id="gv-rempl-nouveau" libelle="Remplaçant" action="Remplacer"
                    on_choisir=Callback::new(move |(n, nouveau): (Uuid, String)| ecriture.lancer(async move {
                        session::client().internat_remplacer_accompagnateur(id, a, n).await?;
                        Ok(format!("{nouveau} remplace l'accompagnateur choisi."))
                    }))/>
            })}
        </section>
    }
}

/// Inviter un interne : une demande d'accord part aussitôt aux titulaires si la sortie est soumise.
#[component]
fn InviterEleves(id: Uuid, ecriture: Ecriture, deja: Vec<Uuid>) -> impl IntoView {
    let deja = StoredValue::new(deja);
    let eleves =
        LocalResource::new(
            move || async move { session::client().internat_preparation_groupe().await },
        );
    view! {
        <section class="classe-section" aria-labelledby="gv-inv">
            <h2 id="gv-inv">"Inviter un élève"</h2>
            {move || match eleves.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/> }.into_any(),
                Some(Ok(p)) => {
                    let choix = RwSignal::new(String::new());
                    let mut options = vec![(String::new(), "Choisir…".to_string())];
                    options.extend(p.internes.iter()
                        .filter(|i| !deja.with_value(|d| d.contains(&i.eleve_id)))
                        .map(|i| (i.eleve_id.to_string(), i.nom_affiche.clone())));
                    if options.len() == 1 {
                        let message = if p.internes.is_empty() {
                            "Aucun interne n'est enregistré : il n'y a personne à inviter."
                        } else {
                            "Tous les internes sont déjà invités."
                        };
                        return view! { <p class="texte-attenue">{message}</p> }.into_any();
                    }
                    view! {
                        <Selection id="gv-inv-eleve" libelle="Élève" valeur=choix options=options
                            aide="Une demande d'accord part aux titulaires ; l'élève ne part qu'avec leur accord."/>
                        <BoutonConfirme id="gv-inviter" libelle="Inviter" titre="Inviter l'élève"
                            message="Une demande d'accord sera envoyée aux titulaires de l'élève. Continuer ?"
                            desactive=Signal::derive(move || ecriture.en_cours.get() || choix.get().is_empty())
                            on_confirmer=Callback::new(move |_| {
                                if let Ok(e) = Uuid::parse_str(&choix.get_untracked()) {
                                    ecriture.lancer(async move {
                                        session::client().internat_inviter_groupe(id, &ElevesAjoutDto { eleves: vec![e] }).await?;
                                        Ok("Élève invité : sa famille est sollicitée.".to_string())
                                    });
                                }
                            })/>
                    }.into_any()
                }
            }}
        </section>
    }
}

fn resume_relance(r: &ResultatRelanceDto) -> String {
    let mut s = if r.destinataires == 0 && r.deja_relances > 0 {
        "Les familles ont déjà été relancées aujourd'hui.".to_string()
    } else {
        format!("{} parent(s) relancé(s).", r.destinataires)
    };
    if r.eleves_sans_destinataire > 0 {
        s.push_str(&format!(
            " {} élève(s) sans parent ayant un compte : les joindre autrement.",
            r.eleves_sans_destinataire
        ));
    }
    s
}

/// Accord ou refus reçu hors ligne (téléphone, papier, en personne) : saisi par le personnel pour le titulaire qui a
/// répondu. Le serveur trace qui l'a reçu ; un refus reçu hors ligne se saisit comme un accord (règle générale 5).
#[component]
fn AccordHorsLigne(groupe: Uuid, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let titulaire = RwSignal::new(String::new());
    let canal = RwSignal::new("telephone".to_string());
    let date = RwSignal::new(String::new());
    let refus = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |_| match composer_accord_hors_ligne(
        &titulaire.get_untracked(),
        !refus.get_untracked(),
        &date.get_untracked(),
        &canal.get_untracked(),
    ) {
        Err(m) => erreur.set(Some(m.to_string())),
        Ok(a) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client()
                    .internat_accord_hors_ligne(groupe, eleve, &a)
                    .await?;
                Ok(if a.accord {
                    "Accord reçu hors ligne enregistré.".to_string()
                } else {
                    "Refus reçu hors ligne enregistré.".to_string()
                })
            });
        }
    };
    view! {
        <details>
            <summary>"Saisir une réponse reçue hors ligne"</summary>
            <SelecteurTitulaire eleve=eleve id=format!("ah-t-{eleve}") libelle="Titulaire qui a répondu" valeur=titulaire/>
            <Selection id=format!("ah-c-{eleve}") libelle="Canal" valeur=canal options=en_options(&CANAUX_ACCORD)/>
            <ChampTexte id=format!("ah-d-{eleve}") libelle="Reçu le" valeur=date genre="date" requis=true/>
            <Case id=format!("ah-r-{eleve}") libelle="C'est un refus" coche=refus/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(envoyer)>
                "Enregistrer la réponse"
            </Bouton>
        </details>
    }
}
