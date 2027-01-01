//! Gestes de l'extrait d'accès réservés à la direction et au délégué aux données (socle 27, lot G3b) :
//! remise malgré une section incomplète (R-RG18), avis du DPO (RGP-152), retrait d'un élément à la main
//! (RGP-151), ajout d'une personne concernée (RGP-302), file des avis attendus et réglages RGPD.
//! Le serveur seul juge des droits ; l'écran masque ce qui serait refusé. `ui.rs` n'est pas étendu.

use ent_web_api::rgpd_extrait_types::{
    AjoutMasquageBody, ArbitrageIncompletBody, AvisDpoBody, ContenuExtraitDto, DecisionSectionBody,
    ExtraitDto, ReglageRgpdBody, SujetBody,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::phrase_echeance;
use super::modele_extrait::{libelle_ligne, sections_a_decider};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Une décision motivée par section en échec ou non couverte : sans elle, l'extrait ne se remet pas.
#[component]
pub fn ArbitrageIncomplet(e: ExtraitDto, demande: Uuid, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let champs: Vec<(String, RwSignal<String>)> = sections_a_decider(&e)
        .into_iter()
        .map(|f| (f, RwSignal::new(String::new())))
        .collect();
    if champs.is_empty() {
        return ().into_any();
    }
    let a_envoyer = champs.clone();
    view! {
        <div class="rgpd-carte">
            <h3>"Remettre malgré les sections incomplètes"</h3>
            <p>
                "La réponse dira au demandeur que ces sections manquent. Écrivez pourquoi, section par section. \
                 Votre décision retire un avis du délégué aux données déjà donné."
            </p>
            {champs.into_iter().map(|(fournisseur, motif)| view! {
                <ZoneTexte id=format!("rgpd-incomplet-{id}-{fournisseur}")
                    libelle=format!("Motif pour la section « {fournisseur} »") valeur=motif/>
            }).collect_view()}
            <Bouton variante=Variante::Secondaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| {
                    let decisions: Vec<DecisionSectionBody> = a_envoyer.iter()
                        .map(|(f, m)| DecisionSectionBody { fournisseur: f.clone(), motif: m.get_untracked() })
                        .filter(|d| d.motif.trim().chars().count() >= 3)
                        .collect();
                    if decisions.is_empty() {
                        ecriture.manque("Écrivez au moins un motif (3 caractères au minimum).");
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client()
                            .rgpd_extrait_arbitrer_incomplet(demande, id, &ArbitrageIncompletBody { decisions })
                            .await
                            .map(|_| "Décision enregistrée.".to_string())
                    });
                })>
                "Décider de remettre sans ces sections"
            </Bouton>
        </div>
    }
    .into_any()
}

/// Avis du délégué aux données sur l'extrait qu'on lui a soumis.
#[component]
pub fn AvisDpo(demande: Uuid, extrait: Uuid, ecriture: Ecriture) -> impl IntoView {
    let avis = RwSignal::new("favorable".to_string());
    let texte = RwSignal::new(String::new());
    view! {
        <div class="rgpd-carte">
            <h3>"Avis du délégué aux données"</h3>
            <Selection id=format!("rgpd-avis-{extrait}") libelle="Avis".to_string() valeur=avis
                options=vec![
                    ("favorable".to_string(), "Favorable".to_string()),
                    ("reserves".to_string(), "Avec réserves".to_string()),
                ]/>
            <ZoneTexte id=format!("rgpd-avis-texte-{extrait}") libelle="Motivation de l'avis".to_string()
                valeur=texte/>
            <Bouton
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| {
                    let b = AvisDpoBody { avis: avis.get_untracked(), texte: texte.get_untracked() };
                    if b.texte.trim().chars().count() < 3 {
                        ecriture.manque("Motivez l'avis (3 caractères au minimum).");
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client().rgpd_extrait_avis(demande, extrait, &b).await
                            .map(|_| "Avis enregistré.".to_string())
                    });
                })>
                "Rendre l'avis"
            </Bouton>
        </div>
    }
}

/// Retire à la main une table, une ligne ou une colonne, avec un motif.
#[component]
pub fn AjoutMasquage(
    contenu: ContenuExtraitDto,
    demande: Uuid,
    extrait: Uuid,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let tables = StoredValue::new(
        contenu
            .sections
            .iter()
            .flat_map(|s| {
                s.tables
                    .iter()
                    .filter(|t| !t.lignes.is_empty())
                    .map(|t| (s.fournisseur.clone(), t.clone()))
            })
            .collect::<Vec<_>>(),
    );
    if tables.with_value(Vec::is_empty) {
        return ().into_any();
    }
    let table = RwSignal::new("0".to_string());
    let ligne = RwSignal::new(String::new());
    let colonne = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    Effect::new(move |_| {
        table.track();
        ligne.set(String::new());
        colonne.set(String::new());
    });
    let options_tables = tables.with_value(|t| {
        t.iter()
            .enumerate()
            .map(|(i, (f, t))| (i.to_string(), format!("{f} · {}", t.nom)))
            .collect::<Vec<_>>()
    });
    let choisie = move || {
        let i: usize = table.get().parse().unwrap_or(0);
        tables.with_value(|t| t.get(i).cloned())
    };
    view! {
        <div class="rgpd-carte">
            <h4>"Retirer un autre élément"</h4>
            <Selection id=format!("rgpd-retrait-table-{extrait}") libelle="Rubrique".to_string()
                valeur=table options=options_tables/>
            {move || choisie().map(|(_, t)| {
                let mut lignes = vec![(String::new(), "Toutes les lignes".to_string())];
                lignes.extend(t.lignes.iter().enumerate()
                    .map(|(i, l)| (i.to_string(), libelle_ligne(i, &l.valeurs))));
                let mut colonnes = vec![(String::new(), "Toutes les informations".to_string())];
                colonnes.extend(t.lignes.first().into_iter()
                    .flat_map(|l| l.valeurs.iter().map(|(c, _)| (c.clone(), c.clone()))));
                view! {
                    <Selection id=format!("rgpd-retrait-ligne-{extrait}") libelle="Ligne".to_string()
                        valeur=ligne options=lignes/>
                    <Selection id=format!("rgpd-retrait-colonne-{extrait}") libelle="Information".to_string()
                        valeur=colonne options=colonnes/>
                }
            })}
            <ChampTexte id=format!("rgpd-retrait-motif-{extrait}") libelle="Motif du retrait (obligatoire)".to_string()
                valeur=motif/>
            <Bouton variante=Variante::Secondaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| {
                    let Some((fournisseur, t)) = choisie() else { return };
                    if motif.get_untracked().trim().chars().count() < 3 {
                        ecriture.manque("Écrivez le motif du retrait (3 caractères au minimum).");
                        return;
                    }
                    let rang: Option<usize> = ligne.get_untracked().parse().ok();
                    // Le serveur désigne une ligne par son identifiant, ou à défaut par son rang.
                    let ligne_id = rang.and_then(|r| t.lignes.get(r)).and_then(|l| l.id);
                    let b = AjoutMasquageBody {
                        fournisseur,
                        table: t.nom.clone(),
                        ligne_id,
                        rang: if ligne_id.is_some() { None } else { rang.map(|r| r as i32) },
                        colonne: Some(colonne.get_untracked()).filter(|c| !c.is_empty()),
                        motif: motif.get_untracked(),
                    };
                    ecriture.lancer(async move {
                        session::client().rgpd_masquage_ajouter(demande, extrait, &b).await
                            .map(|_| { version.update(|v| *v += 1); "Élément retiré de l'extrait.".to_string() })
                    });
                })>
                "Retirer de l'extrait"
            </Bouton>
        </div>
    }
    .into_any()
}

/// Ajoute un autre enfant à une demande faite par un titulaire de l'autorité parentale (fratrie).
#[component]
pub fn AjoutSujet(demande: Uuid, ecriture: Ecriture) -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <details class="rgpd-carte">
            <summary>"Ajouter un frère ou une sœur à la demande"</summary>
            <p class="texte-attenue">
                "Le serveur vérifie que le demandeur a bien l'autorité sur cet élève. Assemblez ensuite un nouvel extrait."
            </p>
            <RechercheEleve id="rgpd-fratrie" libelle="Élève à ajouter" action="Ajouter l'élève"
                on_choisir=Callback::new(move |c| choisi.set(Some(c)))/>
            {move || choisi.get().map(|(id, nom)| view! {
                <p>{format!("Élève choisi : {nom}")}</p>
                <Bouton variante=Variante::Secondaire
                    desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client()
                                .rgpd_sujet_ajouter(demande, &SujetBody { sujet_type: "eleve".into(), sujet_id: id })
                                .await
                                .map(|_| { choisi.set(None); "Élève ajouté à la demande.".to_string() })
                        });
                    })>
                    "Ajouter à la demande"
                </Bouton>
            })}
        </details>
    }
}

/// Les extraits soumis au délégué aux données, du plus urgent au moins urgent.
#[component]
pub fn FileAvis() -> impl IntoView {
    let file = LocalResource::new(|| async { session::client().rgpd_extraits_a_relire().await });
    view! {
        <section class="classe-section" aria-labelledby="rgpd-avis-titre">
            <h2 id="rgpd-avis-titre">"Extraits en attente de l'avis du délégué aux données"</h2>
            {move || match file.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des extraits…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/>
                }.into_any(),
                Some(Ok(v)) if v.is_empty() => {
                    view! { <p class="texte-attenue">"Aucun avis attendu."</p> }.into_any()
                }
                Some(Ok(v)) => view! {
                    <ul class="ui-liste">
                        {v.into_iter().map(|e| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <a class="ui-liste__titre" href=format!("/web/rgpd/demandes/{}", e.demande_id)>
                                        {format!("Demande {} · extrait version {}", e.reference, e.version)}
                                    </a>
                                    <span class="ui-liste__detail">{format!(
                                        "Soumis le {} · échéance légale le {} ({})",
                                        e.soumis_le.format("%d/%m/%Y"),
                                        e.echeance.format("%d/%m/%Y"),
                                        phrase_echeance(e.jours_restants, e.jours_restants < 0)
                                    )}</span>
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Deux réglages de l'établissement ; le serveur borne les valeurs et les journalise.
#[component]
pub fn Reglages() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let reglages = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rgpd_reglages().await }
    });
    view! {
        <details class="rgpd-carte">
            <summary>"Réglages des demandes de droits"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || match reglages.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglages.refetch())/>
                }.into_any(),
                Some(Ok(r)) => view! {
                    <ChampReglage reglage="extrait_disponible_jours"
                        libelle="Jours pendant lesquels un extrait remis en ligne se télécharge (1 à 60)"
                        valeur=r.extrait_disponible_jours ecriture=ecriture/>
                    <ChampReglage reglage="plafond_depots_publics_jour"
                        libelle="Demandes sans compte acceptées par jour (1 à 1000)"
                        valeur=r.plafond_depots_publics_jour ecriture=ecriture/>
                }.into_any(),
            }}
        </details>
    }
}

#[component]
fn ChampReglage(
    reglage: &'static str,
    libelle: &'static str,
    valeur: i32,
    ecriture: Ecriture,
) -> impl IntoView {
    let saisie = RwSignal::new(valeur.to_string());
    view! {
        <ChampTexte id=format!("rgpd-reglage-{reglage}") libelle=libelle.to_string() valeur=saisie genre="number"/>
        <Bouton variante=Variante::Secondaire
            desactive=Signal::derive(move || ecriture.en_cours.get())
            on_click=Callback::new(move |_| {
                let Ok(v) = saisie.get_untracked().trim().parse::<i32>() else {
                    ecriture.manque("Indiquez un nombre entier.");
                    return;
                };
                let b = ReglageRgpdBody { reglage: reglage.into(), valeur: v };
                ecriture.lancer(async move {
                    session::client().rgpd_reglage_modifier(&b).await
                        .map(|_| "Réglage enregistré.".to_string())
                });
            })>
            "Enregistrer"
        </Bouton>
    }
}
