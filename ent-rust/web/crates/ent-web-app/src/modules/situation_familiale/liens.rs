//! Autorité parentale et fin de lien : aperçu des effets, puis confirmation.

use ent_types::dossier::ResponsableDto;
use ent_types::dossier_liens_juridiques::{DecisionAutoriteDto, HistoriqueLienDto};
use ent_web_ui::{
    use_notifications, Alerte, Bouton, Case, ChampTexte, Dialogue, Niveau, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{
    decision, libelle, nom_responsable, options, phrase_effet, SaisieDecision, QUALITES,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn Liens(responsables: Vec<ResponsableDto>, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let moteur = use_droits_moteur();
    let decider = RwSignal::new(None::<(Uuid, String)>);
    let clore = RwSignal::new(None::<(Uuid, String)>);
    let histoire = RwSignal::new(None::<(Uuid, String)>);
    let d_decision = RwSignal::new(false);
    let d_clore = RwSignal::new(false);
    let d_histoire = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(d_decision, decider);
    crate::noyau::dialogue::lier_ouverture(d_clore, clore);
    crate::noyau::dialogue::lier_ouverture(d_histoire, histoire);
    let jour = aujourdhui();
    view! {
        <section class="classe-section" aria-labelledby="sf-liens">
            <h2 id="sf-liens">"Responsables et autorité"</h2>
            <RetourEcriture ecriture=ecriture/>
            {if responsables.is_empty() {
                view! { <p class="texte-attenue">"Aucun responsable enregistré."</p> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste">
                        {responsables.into_iter().map(|r| {
                            let nom = nom_responsable(&r);
                            let termine = r.date_fin.is_some_and(|f| f < jour);
                            let mut detail = vec![r.lien.clone()];
                            detail.push(if r.autorite_parentale { "autorité parentale".into() } else { "sans autorité parentale".to_string() });
                            if r.suspendu_le.is_some() {
                                detail.push("lien suspendu".into());
                            }
                            if let Some(f) = r.date_fin {
                                detail.push(format!("fin le {}", f.format("%d/%m/%Y")));
                            }
                            let (lien, personne) = (r.lien_id, r.personne.id);
                            let (n1, n2, n3) = (nom.clone(), nom.clone(), nom.clone());
                            let (a1, a2, a3) = (
                                format!("Décision sur l'autorité : {nom}"),
                                format!("Mettre fin au lien : {nom}"),
                                format!("Historique juridique : {nom}"),
                            );
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <a class="ui-liste__titre" href=format!("/web/personnes/{personne}")>{nom}</a>
                                        <span class="ui-liste__detail">{detail.join(" · ")}</span>
                                    </div>
                                    {(!termine).then(|| view! {
                                        <Show when=move || moteur.with(|d| d.a("liens.juridique.gerer"))>
                                            <Bouton variante=Variante::Secondaire libelle_accessible=a1.clone()
                                                on_click={let n = n1.clone(); Callback::new(move |_| decider.set(Some((lien, n.clone()))))}>
                                                "Décision sur l'autorité"
                                            </Bouton>
                                        </Show>
                                        <Show when=move || moteur.with(|d| d.a("personnes.gerer"))>
                                            <Bouton variante=Variante::Discret libelle_accessible=a2.clone()
                                                on_click={let n = n2.clone(); Callback::new(move |_| clore.set(Some((lien, n.clone()))))}>
                                                "Mettre fin au lien"
                                            </Bouton>
                                        </Show>
                                    })}
                                    <Show when=move || moteur.with(|d| d.a("responsables.juridique.lire") || d.a("liens.juridique.gerer"))>
                                        <Bouton variante=Variante::Discret libelle_accessible=a3.clone()
                                            on_click={let n = n3.clone(); Callback::new(move |_| histoire.set(Some((lien, n.clone()))))}>
                                            "Historique"
                                        </Bouton>
                                    </Show>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            <Dialogue ouvert=d_decision titre="Décision sur l'autorité parentale" id="sf-decision">
                {move || decider.get().map(|(lien, nom)| view! {
                    <FormulaireDecision lien=lien nom=nom ouvert=d_decision recharger=recharger/>
                })}
            </Dialogue>
            <Dialogue ouvert=d_clore titre="Mettre fin à un lien" id="sf-clore">
                {move || clore.get().map(|(lien, nom)| view! {
                    <FormulaireCloture lien=lien nom=nom ouvert=d_clore ecriture=ecriture/>
                })}
            </Dialogue>
            <Dialogue ouvert=d_histoire titre="Historique juridique du lien" id="sf-histoire">
                {move || histoire.get().map(|(lien, nom)| view! { <Historique lien=lien nom=nom/> })}
            </Dialogue>
        </section>
    }
}

#[component]
fn FormulaireDecision(
    lien: Uuid,
    nom: String,
    ouvert: RwSignal<bool>,
    recharger: Callback<()>,
) -> impl IntoView {
    let qualite = RwSignal::new(String::new());
    let effet_du = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let correction = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    // Effets prévisualisés pour une saisie donnée : toute modification les invalide.
    let apercu = RwSignal::new(None::<(SaisieDecision, DecisionAutoriteDto)>);
    let saisie = Signal::derive(move || SaisieDecision {
        qualite: qualite.get(),
        effet_du: effet_du.get(),
        reference: reference.get(),
        motif: motif.get(),
        correction: correction.get(),
    });
    let a_jour = Signal::derive(move || {
        apercu.with(|a| a.as_ref().is_some_and(|(s, _)| *s == saisie.get()))
    });
    let notifications = use_notifications();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let s = saisie.get_untracked();
        let apercevoir = !a_jour.get_untracked();
        let body = match decision(&s, apercevoir) {
            Ok(b) => b,
            Err(m) => return erreur.set(Some(m)),
        };
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().fam_decision_autorite(lien, &body).await;
            en_cours.set(false);
            match r {
                Ok(d) if apercevoir => apercu.set(Some((s, d))),
                Ok(_) => {
                    notifications.succes("Décision enregistrée.");
                    ouvert.set(false);
                    let _ = recharger.try_run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <form class="pile" on:submit=envoyer novalidate>
            <p>{format!("Lien de {nom}.")}</p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Selection id="sf-qualite" libelle="Nouvelle qualité" valeur=qualite options=options("Choisir…", &QUALITES)/>
            <ChampTexte id="sf-effet" libelle="Date d'effet (aujourd'hui par défaut)" valeur=effet_du genre="date"/>
            <ChampTexte id="sf-ref" libelle="Référence de la pièce (jugement, ordonnance…)" valeur=reference autocomplete="off"/>
            <ZoneTexte id="sf-motif" libelle="Motif" valeur=motif requis=true
                aide="Visible du seul personnel habilité ; jamais transmis aux familles."/>
            <Case id="sf-correction" libelle="Il s'agit de corriger une saisie erronée" coche=correction/>
            {move || apercu.get().filter(|_| a_jour.get()).map(|(_, d)| view! {
                <Alerte niveau=Niveau::Avertissement titre="Effets de cette décision">
                    <p>{format!("{} devient : {}.", libelle(&QUALITES, &d.qualite_avant), libelle(&QUALITES, &d.qualite_apres))}</p>
                    <ul>{d.effets.iter().map(|e| view! { <li>{phrase_effet(e).to_string()}</li> }).collect_view()}</ul>
                </Alerte>
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                <Bouton soumettre=true en_cours=en_cours>
                    {move || if a_jour.get() { "Enregistrer la décision" } else { "Voir les effets" }}
                </Bouton>
            </div>
        </form>
    }
}

#[component]
fn FormulaireCloture(
    lien: Uuid,
    nom: String,
    ouvert: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let fin = RwSignal::new(String::new());
    let confirme = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let texte = fin.get_untracked();
        let date = if texte.trim().is_empty() {
            None
        } else {
            match chrono::NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d") {
                Ok(d) => Some(d),
                Err(_) => return erreur.set(Some("Date invalide.".into())),
            }
        };
        if !confirme.get_untracked() {
            return erreur.set(Some(
                "Confirmez que vous voulez mettre fin à ce lien.".into(),
            ));
        }
        ouvert.set(false);
        ecriture.lancer(async move {
            let d = session::client().fam_clore_lien(lien, date).await?;
            let mut m = "Lien terminé.".to_string();
            for e in &d.effets {
                m.push(' ');
                m.push_str(phrase_effet(e));
            }
            Ok(m)
        });
    };
    view! {
        <form class="pile" on:submit=envoyer novalidate>
            <p>{format!("Le lien de {nom} reste dans l'historique. Après son dernier jour, cette personne n'a plus accès au dossier de l'élève ni l'autorité attachée à ce lien.")}</p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte id="sf-fin" libelle="Dernier jour du lien (aujourd'hui par défaut)" valeur=fin genre="date"/>
            <Case id="sf-fin-ok" libelle="Je confirme la fin de ce lien" coche=confirme/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Danger soumettre=true>"Mettre fin au lien"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Historique(lien: Uuid, nom: String) -> impl IntoView {
    let lu =
        LocalResource::new(move || async move { session::client().fam_decisions_lien(lien).await });
    view! {
        <p>{format!("Lien de {nom}.")}</p>
        {move || match lu.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de l'historique…"/> }.into_any(),
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok(h)) => view! { <Decisions h=h/> }.into_any(),
        }}
    }
}

#[component]
fn Decisions(h: HistoriqueLienDto) -> impl IntoView {
    view! {
        <p>{format!("Qualité actuelle : {}.", libelle(&QUALITES, &h.qualite_courante))}</p>
        {h.motifs_masques.then(|| view! { <p class="texte-attenue">"Les motifs ne vous sont pas ouverts."</p> })}
        <ul class="ui-liste">
            {h.decisions.iter().map(|d| {
                let nature = match d.nature.as_str() {
                    "fin" => "Fin du lien",
                    "correction" => "Correction",
                    _ => "Décision",
                };
                let mut ligne = format!(
                    "{nature} à effet du {} : {}",
                    d.effet_du.format("%d/%m/%Y"),
                    libelle(&QUALITES, &d.qualite_apres)
                );
                if let Some(r) = &d.reference_piece {
                    ligne.push_str(&format!(" · pièce {r}"));
                }
                if let Some(m) = &d.motif {
                    ligne.push_str(&format!(" · {m}"));
                }
                view! { <li class="ui-liste__element"><span class="ui-liste__principal">{ligne}</span></li> }
            }).collect_view()}
        </ul>
    }
}
