//! Paramétrage de l'orientation (OR1) : réglages de l'année, calendrier national daté et sourcé, catalogue des types
//! d'activité, champs de la fiche Avenir, échelle des avis du chef d'établissement.

use chrono::{NaiveDate, NaiveTime};
use ent_web_api::{ChampFicheOri, DateCalendrierOri, ParametresOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::gestes::{CopieAnnee, Reconduction};
use super::modele::date_fr;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const NATURES_DATE: [(&str, &str); 18] = [
    (
        "affelnet_famille_debut",
        "Affelnet : début de saisie famille",
    ),
    ("affelnet_famille_fin", "Affelnet : fin de saisie famille"),
    (
        "affelnet_etab_debut",
        "Affelnet : début de saisie établissement",
    ),
    (
        "affelnet_etab_fin",
        "Affelnet : fin de saisie établissement",
    ),
    ("affelnet_resultats", "Affelnet : résultats"),
    ("affelnet_tour2_debut", "Affelnet : début du tour 2"),
    ("affelnet_tour2_fin", "Affelnet : fin du tour 2"),
    (
        "inscription_accueil_limite",
        "Inscription dans le lycée d'accueil : limite",
    ),
    ("psup_voeux_debut", "Parcoursup : début des vœux"),
    ("psup_voeux_fin", "Parcoursup : fin des vœux"),
    ("psup_confirmation_fin", "Parcoursup : fin de confirmation"),
    ("fiche_avenir_limite", "Fiche Avenir : date limite"),
    (
        "fiche_avenir_consultable",
        "Fiche Avenir : consultable par l'élève",
    ),
    ("psup_admission_debut", "Parcoursup : début des admissions"),
    ("psup_admission_fin", "Parcoursup : fin des admissions"),
    (
        "psup_complementaire_fin",
        "Parcoursup : fin de la phase complémentaire",
    ),
    ("rencontres_debut", "Rencontres obligatoires : début"),
    ("rencontres_fin", "Rencontres obligatoires : fin"),
];

fn libelle_nature(c: &str) -> String {
    NATURES_DATE
        .iter()
        .find(|(k, _)| *k == c)
        .map_or_else(|| c.to_string(), |(_, l)| (*l).to_string())
}

fn date_saisie(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

#[component]
pub fn Parametrage() -> impl IntoView {
    let copie = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <RetourEcriture ecriture=copie/>
        <CopieAnnee quoi=Reconduction::Referentiels ecriture=copie/>
        <Alerte niveau=Niveau::Info titre="Ce paramétrage est réservé à la direction (droit « orientation.parametrer »). Chaque date nationale cite sa source ; une nouvelle date remplace la précédente sans l'effacer."/>
        <ModeAnnee/>
        <Reglages/>
        <Calendrier/>
        <Types/>
        <Formations/>
        <ChampsFiche/>
        <EchelleAvis/>
    }
}

const STATUTS_FORMATION: [(&str, &str); 6] = [
    ("public", "Public"),
    ("prive_contrat", "Privé sous contrat"),
    ("prive_hors_contrat", "Privé hors contrat"),
    ("apprentissage", "Apprentissage"),
    ("superieur", "Enseignement supérieur"),
    ("autre", "Autre"),
];

/// Catalogue des formations visées : ce que les vœux et les correspondances d'affectation proposent.
#[component]
fn Formations() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_formations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let libelle = RwSignal::new(String::new());
    let etablissement = RwSignal::new(String::new());
    let commune = RwSignal::new(String::new());
    let uai = RwSignal::new(String::new());
    let statut = RwSignal::new("public".to_string());
    let statuts: Vec<(String, String)> = STATUTS_FORMATION
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-par-formations">
            <h2 id="ori-par-formations" class="vs-section-titre">"Catalogue des formations"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune formation" message="Ajoutez les formations que vos élèves demandent."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|f| {
                    let (id, archive) = (f.id, f.archive);
                    view! {
                        <p>
                            <strong>{f.libelle.clone()}</strong> " — " {f.etablissement_libelle.clone()} " "
                            {archive.then(|| view! { <Badge libelle="Archivée" ton=TonEtat::Avertissement/> " " })}
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().ori_referentiel_archiver("formations", id, !archive).await?;
                                    Ok(if archive { "Formation rétablie." } else { "Formation archivée." }.to_string())
                                });
                            })>{if archive { "Rétablir" } else { "Archiver" }}</Bouton>
                        </p>
                    }
                }).collect_view().into_any(),
            }}
            <details>
                <summary>"Ajouter une formation"</summary>
                <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let l = libelle.get_untracked().trim().to_string();
                    let e = etablissement.get_untracked().trim().to_string();
                    if l.is_empty() || e.is_empty() { return }
                    let facultatif = |v: String| Some(v.trim().to_string()).filter(|v| !v.is_empty());
                    let (c, u, s) = (facultatif(commune.get_untracked()), facultatif(uai.get_untracked()), statut.get_untracked());
                    ecriture.lancer(async move {
                        session::client().ori_formation_ajouter(&l, &e, c.as_deref(), &s, u.as_deref()).await?;
                        libelle.try_set(String::new());
                        Ok("Formation ajoutée.".to_string())
                    });
                }>
                    <ChampTexte id="ori-par-f-lib" libelle="Formation" valeur=libelle requis=true/>
                    <ChampTexte id="ori-par-f-etab" libelle="Établissement d'accueil" valeur=etablissement requis=true/>
                    <ChampTexte id="ori-par-f-commune" libelle="Commune (facultatif)" valeur=commune/>
                    <ChampTexte id="ori-par-f-uai" libelle="Code UAI (facultatif)" valeur=uai/>
                    <Selection id="ori-par-f-statut" libelle="Statut" valeur=statut options=statuts/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

/// Année « réelle » ou « en doublon » : en doublon, aucun avis d'orientation ne part aux familles sans accord.
#[component]
fn ModeAnnee() -> impl IntoView {
    let mode = LocalResource::new(|| async { session::client().ori_mode().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| mode.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-par-mode">
            <h2 id="ori-par-mode" class="vs-section-titre">"Campagne réelle ou en doublon"</h2>
            {move || match mode.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mode.refetch())/> }.into_any(),
                Some(Ok(v)) => {
                    let doublon = RwSignal::new(v.mode == "doublon");
                    let avis = RwSignal::new(v.avis_familles);
                    view! {
                        <Case id="ori-mode-doublon" libelle="Année tenue en doublon de l'outil actuel" coche=doublon/>
                        <Case id="ori-mode-avis" libelle="En doublon, envoyer quand même les avis aux familles et aux élèves" coche=avis/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let m = if doublon.get_untracked() { "doublon" } else { "reel" };
                                let a = avis.get_untracked();
                                ecriture.lancer(async move {
                                    session::client().ori_mode_maj(m, a).await.map(|()| "Réglage enregistré.".to_string())
                                });
                            })>"Enregistrer"</Bouton>
                        </div>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Reglages() -> impl IntoView {
    let p = LocalResource::new(|| async { session::client().ori_parametres().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| p.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-par-reg">
            <h2 id="ori-par-reg" class="vs-section-titre">"Réglages de l'année"</h2>
            {move || match p.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| p.refetch())/> }.into_any(),
                Some(Ok(v)) => view! { <FormReglages v=v ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormReglages(v: ParametresOri, ecriture: Ecriture) -> impl IntoView {
    let dj = RwSignal::new(v.demi_journees_prevues_defaut.to_string());
    let controle = RwSignal::new(
        v.date_controle_sans_solution
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let cloture = StoredValue::new(
        v.date_cloture_suivi
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let version = v.version;
    view! {
        <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let Ok(n) = dj.get_untracked().trim().parse::<i16>() else { return };
            let c = date_saisie(&controle.get_untracked());
            let f = date_saisie(&cloture.get_value());
            ecriture.lancer(async move {
                session::client().ori_parametres_maj(n, c, f, Some(version)).await?;
                Ok("Réglages enregistrés.".to_string())
            });
        }>
            <ChampTexte id="ori-par-dj" libelle="Demi-journées d'orientation prévues par niveau (par défaut)" valeur=dj genre="number" requis=true/>
            <ChampTexte id="ori-par-controle" libelle="Date du contrôle des élèves sans solution" valeur=controle genre="date"/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Calendrier() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_calendrier().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let nature = RwSignal::new(NATURES_DATE[0].0.to_string());
    let le = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let options: Vec<(String, String)> = NATURES_DATE
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-par-cal">
            <h2 id="ori-par-cal" class="vs-section-titre">"Calendrier national"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Calendrier vide" message="Aucune date posée pour cette année."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|d| view! { <LigneDate d=d ecriture=ecriture/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Poser une date"</summary>
                <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let n = nature.get_untracked();
                    let Some(j) = date_saisie(&le.get_untracked()) else { return };
                    let h = NaiveTime::parse_from_str(heure.get_untracked().trim(), "%H:%M").ok();
                    let s = source.get_untracked().trim().to_string();
                    if s.is_empty() { return }
                    ecriture.lancer(async move {
                        session::client().ori_date_poser(&n, j, h, &s).await?;
                        Ok("Date posée.".to_string())
                    });
                }>
                    <Selection id="ori-par-nature" libelle="Nature" valeur=nature options=options/>
                    <ChampTexte id="ori-par-le" libelle="Date" valeur=le genre="date" requis=true/>
                    <ChampTexte id="ori-par-heure" libelle="Heure (facultative)" valeur=heure genre="time"/>
                    <ChampTexte id="ori-par-source" libelle="Source (circulaire, site officiel…)" valeur=source requis=true/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Poser"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn LigneDate(d: DateCalendrierOri, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    view! {
        <p>
            <strong>{libelle_nature(&d.nature)}</strong> " : " {date_fr(d.le)}
            {d.heure.map(|h| format!(" à {}", h.format("%H:%M")))}
            " — source : " {d.source.clone()} " "
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().ori_date_retirer(id).await?;
                    Ok("Date retirée.".to_string())
                });
            })>"Retirer"</Bouton>
        </p>
    }
}

#[component]
fn Types() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_types().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let compte = RwSignal::new(true);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-par-types">
            <h2 id="ori-par-types" class="vs-section-titre">"Types d'activité"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun type" message="Chargez le catalogue de départ ou créez vos types."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|t| {
                    let id: Uuid = t.id;
                    let archive = t.archive;
                    view! {
                        <p>
                            <strong>{t.libelle.clone()}</strong> " (" {t.code.clone()} ") "
                            {t.compte_demi_journee.then(|| view! { <Badge libelle="Compte en demi-journée" ton=TonEtat::Neutre/> " " })}
                            {archive.then(|| view! { <Badge libelle="Archivé" ton=TonEtat::Avertissement/> " " })}
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().ori_referentiel_archiver("types", id, !archive).await?;
                                    Ok(if archive { "Type rétabli." } else { "Type archivé." }.to_string())
                                });
                            })>{if archive { "Rétablir" } else { "Archiver" }}</Bouton>
                        </p>
                    }
                }).collect_view().into_any(),
            }}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let n = session::client().ori_types_charger().await?;
                        Ok(format!("{n} type(s) ajouté(s) depuis le catalogue de départ."))
                    });
                })>"Charger le catalogue de départ"</Bouton>
            </div>
            <details>
                <summary>"Créer un type"</summary>
                <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let c = code.get_untracked().trim().to_string();
                    let l = libelle.get_untracked().trim().to_string();
                    if c.is_empty() || l.is_empty() { return }
                    let d = compte.get_untracked();
                    ecriture.lancer(async move {
                        session::client().ori_type_ajouter(&c, &l, d).await?;
                        Ok("Type créé.".to_string())
                    });
                }>
                    <ChampTexte id="ori-par-t-code" libelle="Code" valeur=code requis=true/>
                    <ChampTexte id="ori-par-t-lib" libelle="Libellé" valeur=libelle requis=true/>
                    <Case id="ori-par-t-dj" libelle="Compte comme une demi-journée d'orientation" coche=compte/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn ChampsFiche() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_champs_fiche().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let longueur = RwSignal::new("500".to_string());
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-par-champs">
            <h2 id="ori-par-champs" class="vs-section-titre">"Champs de la fiche Avenir"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun champ" message="Ajoutez les rubriques que les professeurs rempliront."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <LigneChamp c=c ecriture=ecriture/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Ajouter un champ"</summary>
                <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let c = code.get_untracked().trim().to_string();
                    let l = libelle.get_untracked().trim().to_string();
                    let Ok(n) = longueur.get_untracked().trim().parse::<i16>() else { return };
                    if c.is_empty() || l.is_empty() { return }
                    ecriture.lancer(async move {
                        session::client().ori_champ_fiche_ajouter(&c, &l, n).await?;
                        Ok("Champ ajouté.".to_string())
                    });
                }>
                    <ChampTexte id="ori-par-c-code" libelle="Code" valeur=code requis=true/>
                    <ChampTexte id="ori-par-c-lib" libelle="Libellé" valeur=libelle requis=true/>
                    <ChampTexte id="ori-par-c-long" libelle="Longueur maximale (caractères)" valeur=longueur genre="number" requis=true/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn LigneChamp(c: ChampFicheOri, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    view! {
        <p>
            <strong>{c.libelle.clone()}</strong> " (" {c.code.clone()} ", " {c.longueur_max} " caractères) "
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().ori_referentiel_archiver("champs", id, true).await?;
                    Ok("Champ archivé.".to_string())
                });
            })>"Archiver"</Bouton>
        </p>
    }
}

#[component]
fn EchelleAvis() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().psup_avis_valeurs().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let rang = RwSignal::new("1".to_string());
    let relecture = RwSignal::new(false);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-par-avis">
            <h2 id="ori-par-avis" class="vs-section-titre">"Échelle des avis du chef d'établissement"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune valeur" message="Définissez l'échelle des avis."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|v| view! {
                    <li>
                        {v.rang} ". " <strong>{v.libelle}</strong> " (" {v.code} ")"
                        {v.exige_relecture.then_some(" — relecture exigée")}
                    </li>
                }).collect_view()}</ul> }.into_any(),
            }}
            <details>
                <summary>"Ajouter une valeur"</summary>
                <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let c = code.get_untracked().trim().to_string();
                    let l = libelle.get_untracked().trim().to_string();
                    let Ok(r) = rang.get_untracked().trim().parse::<i16>() else { return };
                    if c.is_empty() || l.is_empty() { return }
                    let x = relecture.get_untracked();
                    ecriture.lancer(async move {
                        session::client().ori_avis_valeur_ajouter(&c, &l, r, x).await?;
                        Ok("Valeur ajoutée.".to_string())
                    });
                }>
                    <ChampTexte id="ori-par-a-code" libelle="Code" valeur=code requis=true/>
                    <ChampTexte id="ori-par-a-lib" libelle="Libellé" valeur=libelle requis=true/>
                    <ChampTexte id="ori-par-a-rang" libelle="Rang" valeur=rang genre="number" requis=true/>
                    <Case id="ori-par-a-relu" libelle="Exige une relecture avant validation" coche=relecture/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}
