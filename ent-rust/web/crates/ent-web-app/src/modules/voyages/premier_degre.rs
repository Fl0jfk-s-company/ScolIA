//! Premier degré : taux d'encadrement, délais, suivi de l'IEN, case « école-collège cycle 3 », note d'organisation pour la
//! DSDEN et trace de sa transmission ; réglage d'établissement. L'écran n'ajoute aucune règle : tout est calculé et refusé
//! par le serveur. Rien n'est envoyé à l'IEN ni à la DSDEN : seuls des faits saisis par une personne sont enregistrés.

use ent_types::voyages::SortieDetailDto;
use ent_web_api::{ApiError, PremierDegreDto, ReglagePremierDegreDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::achats::telecharger;
use super::modele_premier_degre::{
    date_fr, libelle_ecart_encadrement, libelle_ecart_ien, ligne_ien, ligne_transmission,
    lire_date, lire_reference, phrase_delai, phrase_destination_a_corriger, phrase_echeances_ien,
    phrase_encadrement, APPLICATIONS, EVENEMENTS_IEN,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Signal de date prérempli avec le jour du navigateur après l'hydratation (jamais dans le HTML du serveur).
pub(super) fn date_du_jour() -> RwSignal<String> {
    let s = RwSignal::new(String::new());
    Effect::new(move |_| {
        if s.get_untracked().is_empty() {
            s.set(aujourdhui().to_string());
        }
    });
    s
}

/// Section de la fiche : visible seulement si le serveur répond et que les règles s'appliquent à la sortie.
#[component]
pub fn PremierDegre(d: SortieDetailDto) -> impl IntoView {
    let id = d.sortie.id;
    let porteur = d.acces.porteur;
    let direction = d.acces.valider;
    let visible = porteur || direction || d.acces.autoriser;
    visible.then(move || {
        let etat = LocalResource::new(move || async move { session::client().voyage_premier_degre(id).await });
        let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
        view! {
            {move || match etat.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du premier degré…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(p)) if !p.applicable => ().into_any(),
                Some(Ok(p)) => view! {
                    <section aria-labelledby="voy-pd">
                        <h2 id="voy-pd" class="vs-section-titre">"Premier degré"</h2>
                        <RetourEcriture ecriture=ecriture/>
                        <ContenuPremierDegre id=id p=p direction=direction porteur=porteur ecriture=ecriture/>
                    </section>
                }.into_any(),
            }}
        }
    })
}

#[component]
fn ContenuPremierDegre(
    id: Uuid,
    p: PremierDegreDto,
    direction: bool,
    porteur: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let cycle3 = p.ecole_college_cycle3;
    let basculer = move |ev: leptos::ev::Event| {
        let oui = event_target_checked(&ev);
        ecriture.lancer(async move {
            session::client()
                .voyage_premier_degre_cycle3(id, oui)
                .await?;
            Ok(if oui {
                "Sortie école-collège du cycle 3 notée."
            } else {
                "Sortie école-collège du cycle 3 retirée."
            }
            .to_string())
        });
    };
    view! {
        {p.destination_a_corriger.as_deref().map(|pays| view! {
            <Alerte niveau=Niveau::Avertissement titre=phrase_destination_a_corriger(pays)/>
        })}
        {p.encadrement.as_ref().map(|e| view! {
            <div>
                <h3 class="vs-section-titre">"Taux d'encadrement"</h3>
                <p>
                    <Badge libelle=if e.ecarts.is_empty() { "Conforme" } else { "À corriger" }
                        ton=if e.ecarts.is_empty() { TonEtat::Ok } else { TonEtat::Avertissement }/>
                    {format!(" {}", phrase_encadrement(e))}
                </p>
                <ul class="voy-audit">
                    {e.ecarts.iter().map(|c| view! { <li>{libelle_ecart_encadrement(c)}</li> }).collect_view()}
                </ul>
            </div>
        })}
        {p.delai_directeur.as_ref().map(|dl| view! {
            <p>
                <Badge libelle=if dl.conforme { "Délai respecté" } else { "Délai insuffisant" }
                    ton=if dl.conforme { TonEtat::Ok } else { TonEtat::Avertissement }/>
                {format!(" {}", phrase_delai(dl))}
            </p>
        })}
        {(porteur || direction).then(move || view! {
            <label class="ui-case">
                <input type="checkbox" prop:checked=cycle3 disabled=move || ecriture.en_cours.get() on:change=basculer/>
                <span>"Sortie école-collège du cycle 3 (taux de l'élémentaire)"</span>
            </label>
        })}
        {p.ien.as_ref().map(|i| view! {
            <div>
                <h3 class="vs-section-titre">"Suivi de l'IEN"</h3>
                <p>{phrase_echeances_ien(i)}</p>
                <ul class="voy-audit">
                    {i.ecarts.iter().map(|c| view! { <li>{libelle_ecart_ien(c)}</li> }).collect_view()}
                </ul>
                <p class="texte-attenue">"Un retard de l'administration ne bloque jamais ; seule l'absence de réponse favorable ou un refus peut bloquer, selon le réglage de l'établissement."</p>
            </div>
        })}
        {(!p.ien_historique.is_empty()).then(|| view! {
            <ul class="voy-liste voy-liste--simple">
                {p.ien_historique.iter().map(|l| view! { <li class="voy-ligne">{ligne_ien(l)}</li> }).collect_view()}
            </ul>
        })}
        {(direction && p.ien.is_some()).then(|| view! { <SaisieIen id=id ecriture=ecriture/> })}
        {direction.then(|| view! { <NoteOrganisation id=id transmissions=p.transmissions_dsden.clone() ecriture=ecriture/> })}
    }
}

/// Dépôt ou réponse de l'IEN : fait daté, ajout seul (confirmation avant écriture).
#[component]
fn SaisieIen(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let evenement = RwSignal::new("depose".to_string());
    let le = date_du_jour();
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let options: Vec<(String, String)> = EVENEMENTS_IEN
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            match lire_date(&le.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok(_) => { erreur.set(None); ouvert.set(true); }
            }
        }>
            <Selection id="voy-ien-evt" libelle="Fait à enregistrer" valeur=evenement options=options/>
            <ChampTexte id="voy-ien-date" libelle="Date" valeur=le genre="date" requis=true/>
            <ChampTexte id="voy-ien-ref" libelle="Référence (facultatif)" valeur=reference/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Enregistrer ce fait…"</Bouton>
        </form>
        <Confirmation ouvert=ouvert id="voy-ien-confirmer" titre="Enregistrer ce fait du suivi de l'IEN"
            message="Ce fait est ajouté au suivi et ne pourra plus être modifié. ScolIA n'envoie rien à l'IEN : c'est la trace de ce qui s'est passé."
            libelle_confirmer="Enregistrer" libelle_annuler="Retour"
            on_confirmer=Callback::new(move |_| {
                let Ok(jour) = lire_date(&le.get_untracked()) else { return };
                let (e, r) = (evenement.get_untracked(), lire_reference(&reference.get_untracked()));
                ecriture.lancer(async move {
                    session::client().voyage_ien_suivi(id, &e, jour, r.as_deref()).await?;
                    Ok("Fait enregistré au suivi de l'IEN.".to_string())
                })
            })/>
    }
}

/// Note d'organisation (PDF régénérable) et trace « transmise à la DSDEN » (geste humain, rien n'est envoyé).
#[component]
fn NoteOrganisation(
    id: Uuid,
    transmissions: Vec<ent_web_api::TransmissionDsdenDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let jour = date_du_jour();
    let reference = RwSignal::new(String::new());
    let saisie = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    view! {
        <div>
            <h3 class="vs-section-titre">"Note d'organisation pour la DSDEN"</h3>
            <p class="texte-attenue">"Le document est généré à la demande et n'est pas conservé ; chaque génération est tracée sans nom. Les champs manquants sont écrits « à renseigner »."</p>
            <div class="voy-actions">
                <Bouton variante=Variante::Secondaire
                    on_click=Callback::new(move |_| telecharger(
                        "note-organisation.pdf".to_string(), "application/pdf", erreur,
                        async move { session::client().voyage_note_organisation(id).await },
                    ))>"Télécharger la note d'organisation (PDF)"</Bouton>
            </div>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {(!transmissions.is_empty()).then(|| view! {
                <ul class="voy-liste voy-liste--simple">
                    {transmissions.iter().map(|t| view! { <li class="voy-ligne">{ligne_transmission(t)}</li> }).collect_view()}
                </ul>
            })}
            <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                match lire_date(&jour.get_untracked()) {
                    Err(m) => saisie.set(Some(m)),
                    Ok(_) => { saisie.set(None); ouvert.set(true); }
                }
            }>
                <ChampTexte id="voy-dsden-date" libelle="Transmise à la DSDEN le" valeur=jour genre="date" requis=true/>
                <ChampTexte id="voy-dsden-ref" libelle="Référence (facultatif)" valeur=reference/>
                {move || saisie.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Marquer la note comme transmise à la DSDEN…"</Bouton>
            </form>
            <Confirmation ouvert=ouvert id="voy-dsden-confirmer" titre="Marquer la note comme transmise"
                message="Vous confirmez avoir transmis la note à la DSDEN par vos propres moyens. ScolIA ne l'envoie pas : ce geste ajoute seulement la trace de la transmission, qui ne pourra plus être modifiée."
                libelle_confirmer="Marquer comme transmise" libelle_annuler="Retour"
                on_confirmer=Callback::new(move |_| {
                    let Ok(j) = lire_date(&jour.get_untracked()) else { return };
                    let r = lire_reference(&reference.get_untracked());
                    ecriture.lancer(async move {
                        session::client().voyage_note_transmise(id, j, r.as_deref()).await?;
                        Ok(format!("Transmission du {} notée.", date_fr(j)))
                    })
                })/>
        </div>
    }
}

/// Réglage d'établissement (direction) : application des règles et caractère bloquant de chaque contrôle.
#[component]
pub fn ReglagePremierDegre() -> impl IntoView {
    let reglage = LocalResource::new(|| async { session::client().premier_degre_reglage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglage.refetch()));
    view! {
        {move || match reglage.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du réglage du premier degré…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
            Some(Ok(r)) => view! {
                <section aria-labelledby="voy-pd-reglage">
                    <h2 id="voy-pd-reglage" class="vs-section-titre">"Premier degré : règles de la sortie"</h2>
                    <RetourEcriture ecriture=ecriture/>
                    <FormulairePremierDegre r=r ecriture=ecriture/>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn FormulairePremierDegre(r: ReglagePremierDegreDto, ecriture: Ecriture) -> impl IntoView {
    let application = RwSignal::new(r.application.clone());
    let taux = RwSignal::new(r.taux_bloquant);
    let delai = RwSignal::new(r.delai_bloquant);
    let ien = RwSignal::new(r.ien_reponse_bloquante);
    let options: Vec<(String, String)> = APPLICATIONS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let r = ReglagePremierDegreDto {
                application: application.get_untracked(),
                taux_bloquant: taux.get_untracked(),
                delai_bloquant: delai.get_untracked(),
                ien_reponse_bloquante: ien.get_untracked(),
            };
            ecriture.lancer(async move {
                session::client().premier_degre_reglage_ecrire(&r).await?;
                Ok("Règles du premier degré enregistrées.".to_string())
            });
        }>
            <Selection id="voy-pd-application" libelle="Application des règles du premier degré" valeur=application options=options
                aide="« Selon le profil » lit le degré de l'établissement ; les deux autres choix corrigent à la main."/>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Un écart bloque (case cochée) ou avertit seulement (case décochée)"</legend>
                <Case id="voy-pd-taux" libelle="Taux d'encadrement insuffisant : bloque la confirmation de la liste" coche=taux/>
                <Case id="voy-pd-delai" libelle="Délai du directeur non respecté (sortie sans nuitée) : bloque l'autorisation" coche=delai/>
                <Case id="voy-pd-ien" libelle="Réponse favorable de l'IEN absente (voyage) : bloque l'autorisation" coche=ien/>
            </fieldset>
            <p class="texte-attenue">"Un avertissement est écrit au journal de la sortie, sans nom."</p>
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
        </form>
    }
}
