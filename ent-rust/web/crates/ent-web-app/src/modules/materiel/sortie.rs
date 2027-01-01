//! Matériel (socle 44) : réforme et sortie de l'inventaire. L'écran n'ajoute aucune règle : décision, effacement,
//! propriétaire et dérogation sont jugés par le serveur, qui dit ce qui manque.

use ent_types::materiel::{SortieBienDto, SortieReglagesDto};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;

use super::modele::{
    composer_sortie, ligne_sortie, ligne_sortie_bien, options, DECISIONS, DEVENIRS, METHODES,
    PROPRIETAIRES,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SortieInventaire(
    inventaire: RwSignal<u32>,
    recharger_inventaire: Callback<()>,
) -> impl IntoView {
    // Un bien ajouté plus haut dans la page paraît ici sans recharger.
    let biens = LocalResource::new(move || {
        let _ = inventaire.get();
        async { session::client().materiel_sortie_biens().await }
    });
    let registre = LocalResource::new(|| async { session::client().materiel_sorties().await });
    let reglages =
        LocalResource::new(|| async { session::client().materiel_sortie_reglages().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        biens.refetch();
        registre.refetch();
        reglages.refetch();
        recharger_inventaire.run(());
    }));
    view! {
        <section aria-labelledby="mat-sortie">
            <h2 id="mat-sortie" class="vs-section-titre">"Réforme et sortie de l'inventaire"</h2>
            <p class="texte-attenue">"Un bien sort avec la décision (référence et date), l'effacement des données pour le matériel numérique, et la décision de son propriétaire. Sinon il reste proposé à la réforme. Seule la direction peut déroger, avec un motif conservé."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match reglages.get() {
                Some(Ok(r)) => view! { <Exigences r=r ecriture=ecriture/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglages.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement des exigences…"/> }.into_any(),
            }}
            {move || match biens.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des biens…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| biens.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun bien à l'inventaire."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|b| view! { <Ligne bien=b ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || match registre.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <h3 class="vs-section-titre">"Sorties enregistrées"</h3>
                    <ul class="voy-liste voy-liste--simple">
                        {l.iter().map(|t| view! { <li class="voy-ligne">{ligne_sortie(t)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Exigences(r: SortieReglagesDto, ecriture: Ecriture) -> impl IntoView {
    let decision = RwSignal::new(r.exiger_decision);
    let effacement = RwSignal::new(r.exiger_effacement);
    let proprietaire = RwSignal::new(r.exiger_proprietaire);
    view! {
        <details>
            <summary>"Exigences de sortie (réservé à la direction)"</summary>
            <Case id="mat-exiger-decision" libelle="Exiger la décision de sortie (référence et date)" coche=decision/>
            <Case id="mat-exiger-effacement" libelle="Exiger l'effacement des données du matériel numérique" coche=effacement/>
            <Case id="mat-exiger-proprietaire" libelle="Exiger la décision du propriétaire du bien" coche=proprietaire/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let s = SortieReglagesDto {
                    exiger_decision: decision.get_untracked(),
                    exiger_effacement: effacement.get_untracked(),
                    exiger_proprietaire: proprietaire.get_untracked(),
                };
                ecriture.lancer(async move {
                    session::client().materiel_sortie_reglages_definir(&s).await?;
                    Ok("Exigences enregistrées.".to_string())
                })
            })>"Enregistrer les exigences"</Bouton>
        </details>
    }
}

#[component]
fn Ligne(bien: SortieBienDto, ecriture: Ecriture) -> impl IntoView {
    let (id, version, numerique) = (bien.id, bien.version, bien.numerique);
    // Un refus de sortie pose la marque côté serveur : la ligne l'affiche sans effacer la saisie.
    let proposee = RwSignal::new(bien.reforme_proposee);
    let proprietaire = RwSignal::new(bien.proprietaire.clone().unwrap_or_default());
    let methode = RwSignal::new("reinitialisation".to_string());
    let efface_le = RwSignal::new(String::new());
    let devenir = RwSignal::new("d3e".to_string());
    let decision = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let champ = move |nom: &str| format!("mat-sortie-{nom}-{id}");
    let texte = bien.clone();
    view! {
        <li class="voy-ligne">
            <span>{move || ligne_sortie_bien(&texte, proposee.get())}</span>
            <details>
                <summary>"Réformer ou sortir"</summary>
                <Selection id=champ("proprietaire") libelle="Propriétaire du bien" valeur=proprietaire options=options(&PROPRIETAIRES)/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let p = proprietaire.get_untracked();
                    if p.is_empty() {
                        erreur.set(Some("Choisissez le propriétaire du bien.".into()));
                        return;
                    }
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().materiel_proprietaire(id, &p).await?;
                        Ok("Propriétaire enregistré.".to_string())
                    })
                })>"Enregistrer le propriétaire"</Bouton>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let proposer = !proposee.get_untracked();
                    ecriture.lancer(async move {
                        session::client().materiel_reforme_proposer(id, proposer).await?;
                        Ok(if proposer { "Bien proposé à la réforme." } else { "Proposition retirée." }.to_string())
                    })
                })>{move || if proposee.get() { "Retirer la proposition" } else { "Proposer à la réforme" }}</Bouton>
                {numerique.then(|| view! {
                    <Selection id=champ("methode") libelle="Effacement des données" valeur=methode options=options(&METHODES)/>
                    <ChampTexte id=champ("efface") libelle="Effacé le" valeur=efface_le genre="date"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (m, d) = (methode.get_untracked(), efface_le.get_untracked());
                        if d.is_empty() {
                            erreur.set(Some("Indiquez la date de l'effacement.".into()));
                            return;
                        }
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().materiel_effacement_attester(id, &m, &d).await?;
                            Ok("Effacement attesté.".to_string())
                        })
                    })>"Attester l'effacement"</Bouton>
                })}
                <Selection id=champ("devenir") libelle="Que devient le bien ?" valeur=devenir options=options(&DEVENIRS)/>
                <Selection id=champ("decision") libelle="Décision de sortie" valeur=decision options=options(&DECISIONS)/>
                <ChampTexte id=champ("reference") libelle="Référence de la décision" valeur=reference/>
                <ChampTexte id=champ("date") libelle="Date de la décision" valeur=date genre="date"/>
                <ZoneTexte id=champ("motif") libelle="Motif de dérogation (direction seulement, si une exigence manque)" valeur=motif/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_sortie(version, &devenir.get_untracked(), &decision.get_untracked(), &reference.get_untracked(), &date.get_untracked(), &motif.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(s) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                let r = session::client().materiel_sortir(id, &s).await;
                                if matches!(&r, Err(ent_web_api::ApiError::Conflit(m)) if m.contains("Il manque")) {
                                    proposee.set(true);
                                }
                                r?;
                                Ok("Bien sorti de l'inventaire.".to_string())
                            })
                        }
                    }
                })>"Sortir de l'inventaire"</Bouton>
            </details>
        </li>
    }
}
