//! **Pertes et dégradations** (socle 45, lot BIB7 sans facturation) : constater, suivre et clore.

use ent_types::cdi_lieu::{IssuePerteCdi, NouvellePerteCdi, PerteCdiDto};
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;

use super::modele::{issues_perte, libelle_issue, nettoyer_code, DroitsCdi};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

#[component]
pub fn Pertes(droits: DroitsCdi) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_pertes().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Constater ecriture=ecriture/>
        <section aria-labelledby="cdi-pertes">
            <h3 id="cdi-pertes" class="vs-section-titre">"Constats"</h3>
            <p>"La facturation aux familles n'est pas faite ici."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des constats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun constat" message="Aucune perte ni dégradation enregistrée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| view! { <Constat p=p droits=droits ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Constat(p: PerteCdiDto, droits: DroitsCdi, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let issue = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let ouvert = p.issue.is_none();
    let nature = if p.nature == "perte" {
        "Perte"
    } else {
        "Dégradation"
    };
    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            issues_perte(&p.nature, droits.parametrer)
                .into_iter()
                .map(|(c, l)| (c.to_string(), l.to_string())),
        )
        .collect();
    let clore = move |_| {
        let i = IssuePerteCdi {
            issue: issue.get_untracked(),
            motif: motif.get_untracked(),
        };
        if i.issue.is_empty() {
            ecriture.erreur.set(Some("Choisissez l'issue.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .cdi_clore_perte(id, &i)
                .await
                .map(|()| "Constat clos.".to_string())
        });
    };
    view! {
        <li class="voy-ligne">
            <p>
                <Badge libelle=nature ton=if ouvert { TonEtat::Mal } else { TonEtat::Neutre }/>
                {format!(" {} · {} · {}", p.titre, p.code_barres, date_longue(p.constate_le))}
                {p.emprunteur.clone().map(|n| format!(" · {n}"))}
            </p>
            {(!p.note.is_empty()).then(|| view! { <p>{p.note.clone()}</p> })}
            {p.issue.clone().map(|i| view! { <p>{format!("{}{}", libelle_issue(&i), p.issue_motif.clone().map(|m| format!(" : {m}")).unwrap_or_default())}</p> })}
            {ouvert.then(|| view! {
                <Selection id=format!("cdi-issue-{id}") libelle="Issue" valeur=issue options=options.clone()/>
                <ChampTexte id=format!("cdi-motif-{id}") libelle="Motif (obligatoire pour une remise ou un classement)" valeur=motif/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(clore)>"Clore"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Constater(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let nature = RwSignal::new("perte".to_string());
    let note = RwSignal::new(String::new());
    let envoyer = move |_| {
        let code_barres = match nettoyer_code(&code.get_untracked()) {
            Ok(c) => c,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        let n = NouvellePerteCdi {
            code_barres,
            nature: nature.get_untracked(),
            note: note.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().cdi_constater_perte(&n).await?;
            code.try_set(String::new());
            note.try_set(String::new());
            Ok("Constat enregistré.".to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-constater">
            <h3 id="cdi-constater" class="vs-section-titre">"Constater une perte ou une dégradation"</h3>
            <div class="dis-ligne">
                <ChampTexte id="cdi-perte-code" libelle="Code-barres" valeur=code/>
                <Selection id="cdi-perte-nature" libelle="Nature" valeur=nature
                    options={vec![("perte".to_string(), "Perte".to_string()), ("degradation".to_string(), "Dégradation".to_string())]}/>
                <ChampTexte id="cdi-perte-note" libelle="Note (facultatif)" valeur=note/>
            </div>
            <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Enregistrer le constat"</Bouton>
        </section>
    }
}
