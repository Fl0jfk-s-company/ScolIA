//! `/web/rgpd/gels` « Ne pas supprimer » : les dossiers bloqués, en poser, repousser la revue, lever avec motif.

use ent_web_api::conservation_types::{ConservationMotifReq, GelDto, PoserGelReq, RevueGelReq};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::GesteAvecMotif;
use super::modele::{
    date_saisie, le_jour, libelle_motif_gel, revue_proposee, texte_recevable, MOTIFS_GEL,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_phrase};

#[component]
pub fn PageGels() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let gels = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rgpd_cons_gels().await }
    });
    let moteur = use_droits_moteur();
    let geler = Memo::new(move |_| moteur.with(|m| m.a_etablissement("conservation.geler")));
    view! {
        <Title text="Ne pas supprimer"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Ne pas supprimer".to_string()
            sous_titre="Ces dossiers sont gardés, même après la durée prévue.".to_string()
        />
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        <Show when=move || geler.get()>
            <Ajouter ecriture=ecriture/>
        </Show>
        {move || match gels.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des dossiers gardés…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| gels.refetch())/>
            }.into_any(),
            Some(Ok(l)) => {
                let (leves, ouverts): (Vec<_>, Vec<_>) = l.into_iter().partition(|g| g.leve_le.is_some());
                let peut = geler.get();
                view! {
                    <section class="classe-section" aria-labelledby="gel-ouverts">
                        <h2 id="gel-ouverts">"Dossiers gardés"</h2>
                        {if ouverts.is_empty() {
                            view! { <EtatVide titre="Aucun dossier gardé"/> }.into_any()
                        } else {
                            view! {
                                <ul class="ui-liste">
                                    {ouverts.into_iter().map(|g| view! {
                                        <Gel g=g peut=peut ecriture=ecriture/>
                                    }).collect_view()}
                                </ul>
                            }.into_any()
                        }}
                    </section>
                    {(!leves.is_empty()).then(|| view! {
                        <details class="rgpd-carte">
                            <summary>"Dossiers qui ne sont plus gardés"</summary>
                            <ul class="ui-liste">
                                {leves.into_iter().map(|g| view! {
                                    <Gel g=g peut=false ecriture=ecriture/>
                                }).collect_view()}
                            </ul>
                        </details>
                    })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Ajouter(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let motif = RwSignal::new("contentieux".to_string());
    let note = RwSignal::new(String::new());
    let revue = RwSignal::new(String::new());
    Effect::new(move |_| {
        if revue.with_untracked(String::is_empty) {
            revue.set(revue_proposee(aujourdhui()));
        }
    });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((eleve_id, _)) = eleve.get_untracked() else {
            return ecriture.erreur.set(Some("Choisissez un élève.".into()));
        };
        let Some(revue_le) = date_saisie(&revue.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Donnez la date à laquelle revoir ce choix.".into()));
        };
        let saisie = note.get_untracked();
        let note_valide = texte_recevable(&saisie, 3, 500);
        if !saisie.trim().is_empty() && note_valide.is_none() {
            return ecriture
                .erreur
                .set(Some("La note fait 3 à 500 caractères.".into()));
        }
        let b = PoserGelReq {
            eleve_id,
            motif: motif.get_untracked(),
            note: note_valide,
            revue_le,
        };
        ecriture.lancer(async move {
            session::client().rgpd_cons_gel_poser(&b).await?;
            Ok("Ce dossier ne sera pas supprimé.".to_string())
        });
    };
    let motifs = MOTIFS_GEL
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect::<Vec<_>>();
    view! {
        <details class="rgpd-carte">
            <summary>"Garder un dossier"</summary>
            <RechercheEleve id="gel-eleve" libelle="Chercher l'élève"
                on_choisir=Callback::new(move |c| eleve.set(Some(c)))/>
            <p role="status">{move || eleve.get().map(|(_, n)| format!("Élève choisi : {n}"))}</p>
            <form class="rgpd-formulaire" novalidate on:submit=envoyer>
                <Selection id="gel-motif" libelle="Pourquoi" valeur=motif options=motifs/>
                <ZoneTexte id="gel-note" libelle="Note (facultatif)" valeur=note/>
                <ChampTexte id="gel-revue" libelle="À revoir le" valeur=revue genre="date" requis=true/>
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Ne pas supprimer ce dossier"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Gel(g: GelDto, peut: bool, ecriture: Ecriture) -> impl IntoView {
    let id = g.id;
    let ouvert = g.leve_le.is_none();
    let revue = RwSignal::new(String::new());
    Effect::new(move |_| {
        if revue.with_untracked(String::is_empty) {
            revue.set(revue_proposee(aujourdhui()));
        }
    });
    let prolonger = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(revue_le) = date_saisie(&revue.get_untracked()) else {
            return ecriture.erreur.set(Some("Donnez une date.".into()));
        };
        ecriture.lancer(async move {
            session::client()
                .rgpd_cons_gel_revue(id, &RevueGelReq { revue_le })
                .await?;
            Ok("Date de revue repoussée.".to_string())
        });
    };
    let lever = Callback::new(move |motif: String| {
        ecriture.lancer(async move {
            session::client()
                .rgpd_cons_gel_lever(id, &ConservationMotifReq { motif })
                .await?;
            Ok("Ce dossier n'est plus gardé.".to_string())
        })
    });
    let titre_prolonger = format!("Repousser la revue : {}", g.libelle);
    let titre_lever = format!("Ne plus garder : {}", g.libelle);
    let champ_revue = format!("gel-revue-{id}");
    let champ_motif = format!("gel-levee-{id}");
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{g.libelle}</span>
                <span class="ui-liste__detail">
                    {format!("{}, depuis le {}", libelle_motif_gel(&g.motif), date_heure_phrase(g.pose_le))}
                </span>
                {g.note.map(|n| view! { <span class="ui-liste__detail">{n}</span> })}
                {ouvert.then(|| view! {
                    <span class="ui-liste__detail">{format!("À revoir le {}", le_jour(g.revue_le))}</span>
                })}
                {g.leve_le.map(|d| view! {
                    <span class="ui-liste__detail">
                        {format!("Levé le {}. {}", date_heure_phrase(d), g.leve_motif.clone().unwrap_or_default())}
                    </span>
                })}
                {(ouvert && !g.levable).then(|| view! {
                    <Alerte niveau=Niveau::Info
                        titre="Ce blocage s'arrête tout seul, avec la demande, la somme due ou la réquisition.".to_string()/>
                })}
                {(ouvert && peut).then(|| view! {
                    <details>
                        <summary>{titre_prolonger}</summary>
                        <form class="rgpd-ligne" novalidate on:submit=prolonger>
                            <ChampTexte id=champ_revue libelle="Nouvelle date de revue" valeur=revue genre="date"/>
                            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>
                                "Repousser"
                            </Bouton>
                        </form>
                    </details>
                })}
                {(ouvert && peut && g.levable).then(|| view! {
                    <GesteAvecMotif id=champ_motif titre=titre_lever ecriture=ecriture on_valider=lever/>
                })}
            </div>
            {(ouvert && g.a_revoir).then(|| view! { <Badge libelle="À revoir" ton=TonEtat::Avertissement/> })}
        </li>
    }
}
