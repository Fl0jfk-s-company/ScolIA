//! E9e — doublons probables (`/web/fiches/doublons`).
//!
//! Pour qui : secrétariat et direction. Le serveur rapproche des fiches (même INE, identité exacte,
//! noms proches, même naissance) et note chaque paire ; la fusion se prépare sur un autre écran
//! (`/web/fiches/fusions`, direction) : celui-ci met les
//! deux fiches côte à côte avec les raisons du rapprochement, permet de relancer la détection et de
//! déclarer « ce sont bien deux élèves » (jumeaux, homonymes, fratrie), ce qui retire la paire de la
//! liste. La date de naissance et l'INE n'apparaissent que si les droits du lecteur les ouvrent.

use ent_types::fusion::{DoublonDto, EleveComparaisonDto};
use ent_web_ui::{
    Annonce, Badge, Bouton, Dialogue, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    date_naissance_fr, designation_comparaison, libelle_raison_doublon, libelle_score,
    libelle_statut_eleve, phrase_bilan, resume_doublons, titre_paire, ton_score, LIMITE_FILE,
    MOTIFS_NON_DOUBLON,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

#[component]
pub fn PageDoublonsEleves() -> impl IntoView {
    let droits = use_droits_moteur();
    let liste =
        LocalResource::new(|| async { session::client().doublons_eleves(LIMITE_FILE).await });
    let annonce = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let paire = RwSignal::new(None::<DoublonDto>);
    let motif = RwSignal::new("jumeaux".to_string());
    let recharger = Callback::new(move |_| {
        ouvert.set(false);
        liste.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    let peut_agir = Memo::new(move |_| droits.with(|d| d.a("eleves.identite.modifier")));
    let peut_relancer = Memo::new(move |_| {
        droits.with(|d| d.a("eleves.identite.modifier") || d.a("eleves.fusionner"))
    });
    let peut_fusionner = Memo::new(move |_| droits.with(|d| d.a("eleves.fusionner")));
    Effect::new(move |_| {
        if let Some(Ok(l)) = liste.get() {
            annonce.set(resume_doublons(l.len()));
        }
    });
    let ouvrir = Callback::new(move |d: DoublonDto| {
        motif.set("jumeaux".to_string());
        paire.set(Some(d));
        ouvert.set(true);
    });
    let relancer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .detecter_doublons_eleves()
                .await
                .map(|b| phrase_bilan(b.paires, b.nouvelles, b.devenues_obsoletes))
        });
    });
    let confirmer = Callback::new(move |_| {
        let Some(d) = paire.get_untracked() else {
            return;
        };
        let code = motif.get_untracked();
        let (a, b) = (d.a.id, d.b.id);
        ecriture.lancer(async move {
            session::client()
                .declarer_non_doublon_eleves(a, b, &code)
                .await
                .map(|()| "Paire retirée de la liste : ce sont bien deux élèves.".to_string())
        });
    });
    let options: Vec<(String, String)> = MOTIFS_NON_DOUBLON
        .iter()
        .map(|(v, l)| ((*v).to_string(), (*l).to_string()))
        .collect();
    let occupe = Signal::derive(move || ecriture.en_cours.get());

    view! {
        <Title text="Doublons probables"/>
        <EnTetePage
            surtitre="Qualité des fiches".to_string()
            titre="Doublons probables".to_string()
            sous_titre="Deux fiches qui ressemblent à une même personne. Comparez-les avant toute décision.".to_string()
        />
        <Annonce message=annonce/>
        <Annonce message=Signal::derive(move || ecriture.annonce.get())/>
        <nav class="qualite-liens" aria-label="Qualité des fiches">
            <a href=navigation::FICHES_PROPOSITIONS>"Propositions de modification"</a>
            <Show when=move || peut_fusionner.get()>
                <a href=navigation::FICHES_FUSIONS>"Fusions faites"</a>
            </Show>
            <a href=navigation::ELEVES>"Liste des élèves"</a>
        </nav>
        {move || ecriture.erreur.get().map(|m| view! { <ent_web_ui::Alerte niveau=ent_web_ui::Niveau::Erreur titre=m/> })}
        <div class="qualite-actions">
            <Show when=move || peut_relancer.get()>
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=relancer>
                    "Relancer la détection"
                </Bouton>
            </Show>
        </div>
        <p class="qualite-info">
            {move || if peut_fusionner.get() {
                "Comparez les deux fiches avant de fusionner : un aperçu montre ce qui change, et la fusion s'annule pendant 30 jours."
            } else {
                "La fusion de deux fiches est réservée à la direction : signalez-lui les paires à réunir."
            }}
        </p>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des doublons…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }
                    .into_any()
            }
            Some(Ok(l)) if l.is_empty() => {
                view! {
                    <EtatVide
                        titre=resume_doublons(0)
                        message="Aucune paire ne dépasse le seuil de ressemblance.".to_string()
                    />
                }
                    .into_any()
            }
            Some(Ok(l)) => {
                view! {
                    <p class="qualite-compteur">{resume_doublons(l.len())}</p>
                    <ul class="qualite-liste">
                        {l
                            .into_iter()
                            .map(|d| view! { <li><CarteDoublon d=d peut_agir=peut_agir peut_fusionner=peut_fusionner ouvrir=ouvrir/></li> })
                            .collect_view()}
                    </ul>
                }
                    .into_any()
            }
        }}
        <Dialogue ouvert=ouvert titre="Ce sont bien deux élèves" id="qualite-non-doublon">
            <p>
                {move || {
                    paire
                        .get()
                        .map(|d| format!("{}. La paire ne sera plus signalée tant que leur identité ne change pas.", titre_paire(&d)))
                }}
            </p>
            <Selection id="qualite-non-doublon-motif" libelle="Pourquoi ?" valeur=motif options=options requis=true desactive=occupe/>
            {move || ecriture.erreur.get().map(|m| view! { <ent_web_ui::Alerte niveau=ent_web_ui::Niveau::Erreur titre=m/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>
                    "Retour"
                </Bouton>
                <Bouton en_cours=occupe on_click=confirmer>"Confirmer"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn CarteDoublon(
    d: DoublonDto,
    peut_agir: Memo<bool>,
    peut_fusionner: Memo<bool>,
    ouvrir: Callback<DoublonDto>,
) -> impl IntoView {
    let fusion = format!("{}?a={}&b={}", navigation::FICHES_FUSIONS, d.a.id, d.b.id);
    let fusion = StoredValue::new(fusion);
    let raisons: Vec<String> = d
        .raisons
        .iter()
        .map(|r| libelle_raison_doublon(r))
        .collect();
    let d_ouvrir = d.clone();
    view! {
        <article class="qualite-carte">
            <header class="qualite-carte__entete">
                <h2 class="qualite-carte__titre">{titre_paire(&d)}</h2>
                <Badge libelle=format!("{} ({}/100)", libelle_score(d.score), d.score) ton=ton_score(d.score)/>
            </header>
            <ul class="qualite-raisons" aria-label="Raisons du rapprochement">
                {raisons.into_iter().map(|r| view! { <li>{r}</li> }).collect_view()}
            </ul>
            <div class="qualite-paire">
                <FicheComparee e=d.a.clone()/>
                <FicheComparee e=d.b.clone()/>
            </div>
            <Show when=move || peut_fusionner.get()>
                <p><a href=fusion.get_value()>"Préparer la fusion"</a></p>
            </Show>
            <Show when=move || peut_agir.get()>
                <div class="qualite-actions">
                    <Bouton
                        variante=Variante::Secondaire
                        on_click=Callback::new({
                            let d = d_ouvrir.clone();
                            move |_| ouvrir.run(d.clone())
                        })
                    >
                        "Ce sont bien deux élèves"
                    </Bouton>
                </div>
            </Show>
        </article>
    }
}

#[component]
pub(super) fn FicheComparee(e: EleveComparaisonDto) -> impl IntoView {
    let nom = designation_comparaison(&e);
    let href = lien_fiche(e.id);
    let etiquette = nom.clone();
    view! {
        <section class="qualite-fiche" aria-label=etiquette>
            <h3><a href=href>{nom}</a></h3>
            <dl>
                <dt>"Classe"</dt>
                <dd>{e.classe.clone().filter(|c| !c.trim().is_empty()).unwrap_or_else(|| "—".to_string())}</dd>
                <dt>"Statut"</dt>
                <dd>{libelle_statut_eleve(&e.statut)}</dd>
                {e.date_naissance.map(|n| view! { <dt>"Né(e) le"</dt><dd>{date_naissance_fr(n)}</dd> })}
                {e.ine.clone().map(|i| view! { <dt>"INE"</dt><dd>{i}</dd> })}
            </dl>
        </section>
    }
}

fn lien_fiche(id: Uuid) -> String {
    format!("{}/{id}", navigation::ELEVES)
}
