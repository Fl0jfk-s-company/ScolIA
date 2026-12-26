//! Consignes de santé (socle 34, lot S2c, écrans SW5) : `/web/sante/consignes`. Une consigne dit à l'adulte **quoi
//! faire**, jamais pourquoi (catalogue fermé du serveur). Écran : liste du jour par audience (restauration,
//! professeurs, sorties, internat de nuit, AESH), consignes d'un élève, publication d'une consigne **sans PAI**
//! (motif codé, trois mois au plus) et retrait par le cercle de soins. Qui lit quelle audience, les élèves à fiche
//! protégée (comptés, jamais listés) et le cercle sont décidés par le serveur ; l'écran traduit ses refus.
//! Les consignes d'un PAI se publient par la version signée du PAI (autre écran) ; l'export CSV de la restauration
//! reste une route serveur.

pub mod modele;

use ent_web_api::{ApiError, ConsigneSante, ConsignesDuJour, EntreeConsigne, TrousseConsigne};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    audiences_permises, audiences_texte, libelle_conservation, libelle_etat_trousse, libelle_motif,
    libelle_source, nom_complet, options_audiences, options_catalogue, options_motifs,
    peut_retirer, phrase_ligne, ton_etat_trousse, valider_publication, validite, Brouillon,
    AUDIENCES,
};

#[component]
pub fn PageConsignesSante() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Consignes de santé"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Consignes de santé".to_string()
            sous_titre="Ce qu'il faut faire pour un élève, jamais pourquoi. Chaque lecture est tracée.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <DuJour version=version/>
        <UnEleve ecriture=ecriture version=version/>
        {move || {
            let m = moteur.get();
            (m.peut_lire_sante() || m.peut_saisir_sante())
                .then(|| view! { <Publication ecriture=ecriture/> })
        }}
    }
}

// ── Liste du jour ──────────────────────────────────────────────────────────────────────────────

#[component]
fn DuJour(version: RwSignal<u32>) -> impl IntoView {
    // Un professeur ne lit pas la liste de la restauration : on lui ouvre d'abord la sienne.
    let audience = RwSignal::new(
        if use_droits().get_untracked().mes_classes {
            "professeurs"
        } else {
            "restauration"
        }
        .to_string(),
    );
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let a = audience.get();
        async move { session::client().sante_consignes_du_jour(&a).await }
    });
    view! {
        <section class="scn-section" aria-labelledby="scn-jour">
            <h2 id="scn-jour" class="vs-section-titre">"Consignes du jour"</h2>
            <Selection id="scn-audience" libelle="Pour qui ?" valeur=audience options=options_audiences()
                aide="Vous ne lisez que les audiences qui vous concernent."/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux consignes de cette audience."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <ListeDuJour liste=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeDuJour(liste: ConsignesDuJour) -> impl IntoView {
    let masques = liste.masques;
    let vide = liste.eleves.is_empty();
    view! {
        {(masques > 0).then(|| view! {
            <Alerte niveau=Niveau::Info titre=format!("{masques} autre(s) élève(s) : voir l'infirmerie.")/>
        })}
        {if vide {
            view! { <EtatVide titre="Aucune consigne" message="Aucune consigne en vigueur pour cette audience aujourd'hui."/> }.into_any()
        } else {
            view! {
                <ul class="scn-liste">
                    {liste.eleves.into_iter().map(|e| {
                        let nom = nom_complet(&e.prenom, &e.nom);
                        let phrase = phrase_ligne(&nom, e.classe.as_deref(), &e.consignes);
                        view! {
                            <li class="scn-ligne" aria-label=phrase>
                                <div class="scn-ligne__tete">
                                    <strong>{nom}</strong>
                                    {e.classe.clone().map(|c| view! { <span>{c}</span> })}
                                </div>
                                <ul class="scn-consignes">
                                    {e.consignes.into_iter().map(|c| view! { <li>{c.libelle}</li> }).collect_view()}
                                </ul>
                                <Trousses trousses=e.trousses/>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
    }
}

#[component]
fn Trousses(trousses: Vec<TrousseConsigne>) -> impl IntoView {
    view! {
        {trousses.into_iter().map(|t| view! {
            <p class="scn-trousse">
                <span>{format!("Trousse : {}", t.lieu)}</span>
                <Badge libelle=libelle_etat_trousse(&t.etat) ton=ton_etat_trousse(&t.etat)/>
                {(!libelle_conservation(&t.conservation).is_empty())
                    .then(|| view! { <span class="texte-attenue">{libelle_conservation(&t.conservation)}</span> })}
            </p>
        }).collect_view()}
    }
}

// ── Un élève ───────────────────────────────────────────────────────────────────────────────────

#[component]
fn UnEleve(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let choix = RwSignal::new(None::<(Uuid, String)>);
    let resultat = RwSignal::new(None::<Result<ent_web_api::ConsignesEleveSante, ApiError>>);
    let en_cours = RwSignal::new(false);
    let a_retirer = RwSignal::new(None::<Uuid>);
    let ouvert = RwSignal::new(false);
    let charger = move |id: Uuid| {
        en_cours.set(true);
        spawn_local(async move {
            resultat.set(Some(session::client().sante_consignes_eleve(id).await));
            en_cours.set(false);
        });
    };
    let ouvrir = Callback::new(move |(id, nom): (Uuid, String)| {
        choix.set(Some((id, nom)));
        resultat.set(None);
        charger(id);
    });
    // Après une écriture (retrait, publication), la fiche affichée est relue.
    Effect::new(move |_| {
        let _ = version.get();
        if let Some((id, _)) = choix.get_untracked() {
            charger(id);
        }
    });
    let retirer = Callback::new(move |_| {
        if let Some(id) = a_retirer.get_untracked() {
            ecriture.lancer(async move {
                session::client().sante_consigne_retirer(id).await?;
                Ok("Consigne retirée.".to_string())
            });
        }
    });
    view! {
        <section class="scn-section" aria-labelledby="scn-eleve">
            <h2 id="scn-eleve" class="vs-section-titre">"Les consignes d'un élève"</h2>
            <RechercheEleve id="scn-eleve-recherche" libelle="Élève (nom ou prénom)" action="Voir les consignes de" on_choisir=ouvrir/>
            {move || choix.get().map(|(_, nom)| view! { <h3 class="scn-titre">{nom}</h3> })}
            {move || {
                if en_cours.get() && resultat.with(Option::is_none) {
                    return view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any();
                }
                match resultat.get() {
                    None => ().into_any(),
                    Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => view! {
                        <Alerte niveau=Niveau::Info titre="Aucune consigne ne peut être affichée pour cet élève."/>
                    }.into_any(),
                    Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=message_echec(e)/> }.into_any(),
                    Some(Ok(r)) if r.consignes.is_empty() && r.trousses.is_empty() => {
                        view! { <EtatVide titre="Aucune consigne" message="Aucune consigne ne s'applique à cet élève."/> }.into_any()
                    }
                    Some(Ok(r)) => {
                        let cercle = r.cercle;
                        view! {
                            <ul class="scn-liste">
                                {r.consignes.into_iter().map(|c| view! { <LigneConsigne c=c cercle=cercle a_retirer=a_retirer ouvert=ouvert/> }).collect_view()}
                            </ul>
                            <Trousses trousses=r.trousses/>
                        }.into_any()
                    }
                }
            }}
            <ConfirmationDetaillee
                ouvert=ouvert
                id="scn-retirer"
                titre="Retirer la consigne"
                message="Retirer cette consigne maintenant ? Les adultes concernés ne la verront plus ; l'historique reste au cercle de soins et le retrait ne se défait pas."
                libelle_confirmer="Retirer"
                danger=true
                on_confirmer=retirer
            />
        </section>
    }
}

#[component]
fn LigneConsigne(
    c: ConsigneSante,
    cercle: bool,
    a_retirer: RwSignal<Option<Uuid>>,
    ouvert: RwSignal<bool>,
) -> impl IntoView {
    let id = c.id;
    let peut = peut_retirer(&c, cercle);
    let retiree = c.retire_le.is_some();
    let source = c.source.as_deref().map(libelle_source);
    let motif = c.motif_manuelle.as_deref().map(libelle_motif);
    view! {
        <li class="scn-ligne" aria-label=format!("{} : {}", c.libelle, validite(&c))>
            <div class="scn-ligne__tete">
                <strong>{c.libelle.clone()}</strong>
                {retiree.then(|| view! { <Badge libelle="Retirée" ton=TonEtat::Neutre/> })}
                {source.map(|s| view! { <Badge libelle=s ton=TonEtat::Info/> })}
            </div>
            <p class="texte-attenue">{format!("Pour : {} ; {}.", audiences_texte(&c), validite(&c))}</p>
            {motif.map(|m| view! { <p class="texte-attenue">{format!("Motif : {m}.")}</p> })}
            {peut.then(|| view! {
                <div class="scn-actions">
                    <Bouton variante=Variante::Danger libelle_accessible=format!("Retirer la consigne : {}", c.libelle)
                        on_click=Callback::new(move |_| { a_retirer.set(Some(id)); ouvert.set(true); })>"Retirer"</Bouton>
                </div>
            })}
        </li>
    }
}

// ── Publier une consigne sans PAI ──────────────────────────────────────────────────────────────

#[component]
fn Publication(ecriture: Ecriture) -> impl IntoView {
    let catalogue =
        LocalResource::new(|| async { session::client().sante_consignes_catalogue().await });
    view! {
        <section class="scn-section" aria-labelledby="scn-publier">
            <h2 id="scn-publier" class="vs-section-titre">"Publier une consigne sans PAI"</h2>
            <p class="texte-attenue">
                "Mesure temporaire dans l'attente d'un PAI ou d'un certificat : trois mois au plus. Les consignes d'un PAI se publient par sa version signée."
            </p>
            {move || match catalogue.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| catalogue.refetch())/> }.into_any(),
                Some(Ok(c)) => view! { <FormulairePublication catalogue=c ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulairePublication(catalogue: Vec<EntreeConsigne>, ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let code = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let cases: Vec<(&'static str, &'static str, RwSignal<bool>)> = AUDIENCES
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let cases = StoredValue::new(cases);
    let catalogue = StoredValue::new(catalogue);
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(options_catalogue(&catalogue.get_value()))
        .collect();
    let motifs: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(options_motifs())
        .collect();
    // Une audience non prévue pour la consigne choisie n'est pas cochable.
    let permises = Memo::new(move |_| audiences_permises(&catalogue.get_value(), &code.get()));
    Effect::new(move |_| {
        let p = permises.get();
        for (c, _, s) in cases.get_value() {
            if !p.iter().any(|x| x == c) {
                s.set(false);
            }
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = Brouillon {
            eleve: eleve.get_untracked().map(|(id, _)| id),
            code: code.get_untracked(),
            audiences: cases
                .get_value()
                .iter()
                .filter(|(_, _, s)| s.get_untracked())
                .map(|(c, _, _)| c.to_string())
                .collect(),
            motif: motif.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
        };
        match valider_publication(&b, &catalogue.get_value(), aujourdhui()) {
            Err(m) => erreur.set(Some(m)),
            Ok(saisie) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().sante_consigne_publier(&saisie).await?;
                    Ok("Consigne publiée.".to_string())
                });
            }
        }
    };
    view! {
        <form class="scn-formulaire" on:submit=soumettre novalidate=true>
            {move || match eleve.get() {
                Some((_, nom)) => view! {
                    <p><strong>{format!("Élève : {nom}")}</strong></p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(None))>"Changer d'élève"</Bouton>
                }.into_any(),
                None => view! {
                    <RechercheEleve id="scn-pub-recherche" libelle="Élève (nom ou prénom)" action="Choisir l'élève"
                        on_choisir=Callback::new(move |(id, nom): (Uuid, String)| eleve.set(Some((id, nom)))) />
                }.into_any(),
            }}
            <Selection id="scn-code" libelle="Consigne" valeur=code options=options requis=true/>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Pour qui ?"</legend>
                {cases.get_value().into_iter().map(|(c, l, s)| {
                    let desactive = Signal::derive(move || !permises.get().iter().any(|x| x == c));
                    view! { <Case id=format!("scn-aud-{c}") libelle=l coche=s desactive=desactive/> }
                }).collect_view()}
            </fieldset>
            <Selection id="scn-motif" libelle="Motif" valeur=motif options=motifs requis=true/>
            <ChampTexte id="scn-du" libelle="Premier jour (facultatif)" valeur=du genre="date" aide="Aujourd'hui par défaut."/>
            <ChampTexte id="scn-au" libelle="Dernier jour" valeur=au genre="date" requis=true aide="Trois mois au plus après le premier jour."/>
            {move || erreur.get().map(|m| view! { <p class="scn-erreur" role="alert">{m}</p> })}
            <div class="scn-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Publier"</Bouton>
            </div>
        </form>
    }
}
