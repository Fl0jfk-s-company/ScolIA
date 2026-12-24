//! Bilan et clôture d'une sortie rentrée : bilan pédagogique, coût réel, décision sur l'excédent ou le déficit, clôture.
//! L'écran n'ajoute aucune règle (droits, format du coût, cohérence de la décision, conditions de clôture : serveur).

use ent_types::voyages::{BilanDto, SortieDetailDto};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;

use super::budget::modele::euros;
use super::modele_bilan::{
    composer_cout, composer_decision, composer_pedagogique, decisions_possibles, libelle_decision,
    phrase_solde, restant_a_faire,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Bilan(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let visible = matches!(d.sortie.etat.as_str(), "rentree" | "close")
        && (d.acces.porteur || d.acces.valider || d.acces.budget_valider);
    visible.then(move || {
        let bilan = LocalResource::new(move || async move { session::client().voyage_bilan(id).await });
        view! {
            <section aria-labelledby="voy-bilan">
                <h2 id="voy-bilan" class="vs-section-titre">"Bilan et clôture"</h2>
                {move || match bilan.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement du bilan…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/> }.into_any(),
                    Some(Ok(b)) => view! { <BilanContenu id=id b=b ecriture=ecriture/> }.into_any(),
                }}
            </section>
        }
    })
}

#[component]
fn BilanContenu(id: uuid::Uuid, b: BilanDto, ecriture: Ecriture) -> impl IntoView {
    let close = b.etat_sortie == "close";
    let pedagogique = RwSignal::new(b.pedagogique.clone().unwrap_or_default());
    let incidents = RwSignal::new(b.incidents.clone().unwrap_or_default());
    let termine = RwSignal::new(b.pedagogique_termine);
    let cout = RwSignal::new(
        b.cout_reel_centimes
            .map(super::budget::modele::saisie_depuis_centimes)
            .unwrap_or_default(),
    );
    let decision = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options = decisions_possibles(b.solde_centimes);
    let reste = restant_a_faire(&b);
    let solde = phrase_solde(&b);
    let decidee = b.decision.clone();
    let pret = b.pret_a_clore;
    view! {
        {solde.map(|s| view! { <p><strong>{s}</strong></p> })}
        {decidee.map(|dec| view! {
            <p>{format!("Décision : {} ({})", libelle_decision(&dec.type_), euros(dec.montant_centimes))}
               {dec.motif.map(|m| format!(" · {m}"))}</p>
        })}
        {close.then(|| view! { <Alerte niveau=Niveau::Succes titre="Sortie clôturée : plus rien ne change."/> })}
        {(!close).then(|| view! {
            <ZoneTexte id="voy-bilan-ped" libelle="Bilan pédagogique" valeur=pedagogique/>
            <ZoneTexte id="voy-bilan-inc" libelle="Incidents (facultatif)" valeur=incidents/>
            <Case id="voy-bilan-fini" libelle="Le bilan pédagogique est terminé" coche=termine/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <div class="voy-actions">
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_pedagogique(&pedagogique.get_untracked(), &incidents.get_untracked(), termine.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(s) => { erreur.set(None); ecriture.lancer(async move {
                            session::client().voyage_bilan_pedagogique(id, &s).await?;
                            Ok("Bilan pédagogique enregistré.".to_string())
                        }) }
                    }
                })>"Enregistrer le bilan pédagogique"</Bouton>
            </div>
            <ChampTexte id="voy-bilan-cout" libelle="Coût réel total (en euros)" valeur=cout aide="Par exemple 12500,50 — comptabilité et direction."/>
            <div class="voy-actions">
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_cout(&cout.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(c) => { erreur.set(None); ecriture.lancer(async move {
                            session::client().voyage_bilan_cout_reel(id, &c).await?;
                            Ok("Coût réel enregistré.".to_string())
                        }) }
                    }
                })>"Enregistrer le coût réel"</Bouton>
            </div>
            {(!options.is_empty() && b.decision.is_none()).then(|| view! {
                <Selection id="voy-bilan-decision" libelle="Décision sur le solde" valeur=decision options=options.clone()/>
                <ZoneTexte id="voy-bilan-motif" libelle="Motif" valeur=motif/>
                <div class="voy-actions">
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_decision(&decision.get_untracked(), &motif.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(s) => { erreur.set(None); ecriture.lancer(async move {
                                session::client().voyage_bilan_decision(id, &s).await?;
                                Ok("Décision enregistrée.".to_string())
                            }) }
                        }
                    })>"Enregistrer la décision"</Bouton>
                </div>
            })}
            {(!pret).then(|| view! {
                <p class="texte-attenue">{format!("Avant la clôture : {}.", if reste.is_empty() { "le serveur vérifie les conditions".to_string() } else { reste.join(", ") })}</p>
            })}
            <div class="voy-actions">
                <Bouton variante=Variante::Primaire desactive=!pret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().voyage_cloture(id).await?;
                        Ok("Sortie clôturée.".to_string())
                    })
                })>"Clôturer la sortie"</Bouton>
            </div>
        })}
    }
}
