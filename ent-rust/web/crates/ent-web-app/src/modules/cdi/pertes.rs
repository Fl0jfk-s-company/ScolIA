//! **Pertes et dégradations** (socle 45, lot BIB7 sans facturation) : constater, suivre et clore.

use ent_types::cdi_lieu::{
    BaremeCdiDto, IssuePerteCdi, NouvellePerteCdi, PerteCdiDto, SommePerteCdiDto,
};
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;

use super::modele::{
    avis_de_somme, centimes, euros, export_pertes_csv, issues_perte, libelle_issue, nettoyer_code,
    DroitsCdi,
};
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
        {droits.parametrer.then(|| view! { <Bareme ecriture=ecriture/> })}
        <section aria-labelledby="cdi-pertes">
            <h3 id="cdi-pertes" class="vs-section-titre">"Constats"</h3>
            <p>"La facture reste dans l'outil comptable : préparez ici la somme, l'avis et l'export."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des constats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun constat" message="Aucune perte ni dégradation enregistrée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <p><a href=export_pertes_csv(&l) download="pertes-cdi.csv">"Exporter les sommes à réclamer (CSV)"</a></p>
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
            {(!ouvert).then(|| p.montant_centimes.filter(|m| *m > 0).map(|m| view! { <p>{format!("Somme demandée : {} euros", euros(m))}</p> }))}
            {ouvert.then(|| view! { <Somme p=p.clone() ecriture=ecriture/> })}
            {ouvert.then(|| view! {
                <Selection id=format!("cdi-issue-{id}") libelle="Issue" valeur=issue options=options.clone()/>
                <ChampTexte id=format!("cdi-motif-{id}") libelle="Motif (obligatoire pour une remise ou un classement)" valeur=motif/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(clore)>"Clore"</Bouton>
            })}
        </li>
    }
}

/// La somme proposée vient du barème ; elle s'ajuste tant que le constat est ouvert.
#[component]
fn Somme(p: PerteCdiDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let montant = RwSignal::new(euros(p.montant_centimes.unwrap_or(0)));
    let reference = RwSignal::new(p.reference_externe.clone().unwrap_or_default());
    let avis = p
        .montant_centimes
        .filter(|m| *m > 0 && p.emprunteur.is_some())
        .map(|m| avis_de_somme(&p, m));
    view! {
        <details>
            <summary>{format!("Somme à réclamer : {} euros", euros(p.montant_centimes.unwrap_or(0)))}</summary>
            <ChampTexte id=format!("cdi-somme-{id}") libelle="Somme en euros (0 : rien à réclamer)" valeur=montant inputmode="decimal"/>
            <ChampTexte id=format!("cdi-ref-{id}") libelle="Référence dans l'outil comptable (facultatif)" valeur=reference/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Some(montant_centimes) = centimes(&montant.get_untracked()) else {
                    ecriture.erreur.set(Some("Somme en euros, par exemple 12 ou 12,50.".into()));
                    return;
                };
                let s = SommePerteCdiDto { montant_centimes, reference_externe: reference.get_untracked() };
                ecriture.lancer(async move {
                    session::client().cdi_somme_perte(id, &s).await.map(|()| "Somme enregistrée.".to_string())
                });
            })>"Enregistrer la somme"</Bouton>
            {avis.map(|avis_de_somme_data| view! { <p><a href=avis_de_somme_data download="avis-de-somme.txt">"Avis de somme à payer"</a></p> })}
        </details>
    }
}

#[component]
fn Bareme(ecriture: Ecriture) -> impl IntoView {
    let forfait = RwSignal::new(String::new());
    let pourcent = RwSignal::new(String::new());
    leptos::task::spawn_local(async move {
        if let Ok(b) = session::client().cdi_bareme().await {
            forfait.try_set(euros(b.forfait_perte_centimes));
            pourcent.try_set(b.degradation_pourcent.to_string());
        }
    });
    view! {
        <details>
            <summary>"Barème des pertes"</summary>
            <p class="texte-attenue">"Perte : le prix d'achat de l'exemplaire, ou ce forfait s'il est inconnu."</p>
            <ChampTexte id="cdi-bareme-forfait" libelle="Forfait en euros" valeur=forfait inputmode="decimal"/>
            <ChampTexte id="cdi-bareme-pourcent" libelle="Dégradation : part réclamée (en %)" valeur=pourcent inputmode="numeric"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let (Some(forfait_perte_centimes), Ok(degradation_pourcent)) =
                    (centimes(&forfait.get_untracked()), pourcent.get_untracked().trim().parse::<i32>())
                else {
                    ecriture.erreur.set(Some("Indiquez un forfait en euros et un pourcentage entier.".into()));
                    return;
                };
                let b = BaremeCdiDto { forfait_perte_centimes, degradation_pourcent };
                ecriture.lancer(async move {
                    session::client().cdi_regler_bareme(&b).await.map(|()| "Barème enregistré.".to_string())
                });
            })>"Enregistrer le barème"</Bouton>
            <BaremeEnSeance ecriture=ecriture/>
        </details>
    }
}

/// Proposé seulement s'il existe une séance dont l'ordre du jour est encore ouvert et que le compte peut la lire.
#[component]
fn BaremeEnSeance(ecriture: Ecriture) -> impl IntoView {
    let seances = LocalResource::new(|| async { session::client().seances().await });
    let choix = RwSignal::new(String::new());
    move || {
        let Some(Ok(liste)) = seances.get() else {
            return ().into_any();
        };
        let options: Vec<(String, String)> = liste
            .into_iter()
            .filter(|s| s.etat == "preparation" || s.etat == "convoquee")
            .map(|s| {
                let libelle = format!("{}, {}", s.instance_libelle, date_longue(s.date_seance));
                (s.id.to_string(), libelle)
            })
            .collect();
        if options.is_empty() {
            return ().into_any();
        }
        view! {
            <Selection id="cdi-bareme-seance" libelle="Inscrire à l'ordre du jour de" valeur=choix
                options=std::iter::once((String::new(), "Choisir une séance".to_string())).chain(options).collect()/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Ok(seance) = choix.get_untracked().parse() else {
                    ecriture.erreur.set(Some("Choisissez une séance.".into()));
                    return;
                };
                ecriture.lancer(async move {
                    session::client().cdi_inscrire_bareme(seance).await.map(|()| "Barème inscrit à l'ordre du jour.".to_string())
                });
            })>"Inscrire le barème"</Bouton>
        }
        .into_any()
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
