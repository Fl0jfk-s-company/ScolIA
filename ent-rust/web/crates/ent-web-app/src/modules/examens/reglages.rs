//! Règles de l'établissement et référentiels des examens (socle 38, EX1) : `/web/examens/reglages`. Règles
//! (`examens.parametrer`, version lue renvoyée : conflit si quelqu'un d'autre a modifié entre-temps), mesures
//! d'aménagement (catalogue partagé avec l'inclusion, aucun diagnostic) et certifications (Pix, ASSR, ASNS, PSC1…).
//! Un référentiel s'archive, il ne se supprime jamais.

use ent_types::examens::{CertificationDto, MesureRefDto, ReglesDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EtatVide, Niveau, OptionSegment, Segmente, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::commun::GardeExamens;
use super::modele::{
    brouillon_depuis_regles, libelle_famille, libelle_nature_certification, libelle_unite,
    options_famille, options_nature_certification, options_unite, trier_certifications,
    valider_certification, valider_mesure, valider_regles, BrouillonCertification, BrouillonMesure,
    BrouillonRegles,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session as session_web;

#[component]
pub fn PageReglagesExamens() -> impl IntoView {
    view! {
        <Title text="Règles et référentiels des examens"/>
        <GardeExamens titre="Règles et référentiels" sous_titre="Les réglages d'examen de l'établissement, les mesures d'aménagement et les certifications.">
            <Contenu/>
        </GardeExamens>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let section = RwSignal::new("regles".to_string());
    view! {
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::EXAMENS>"Examens"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Règles et référentiels"</span>
        </nav>
        <Segmente nom="exa-reglages-section" legende="Section" valeur=section
            options=vec![
                OptionSegment::new("regles", "Règles"),
                OptionSegment::new("mesures", "Mesures d'aménagement"),
                OptionSegment::new("certifications", "Certifications"),
            ]/>
        // Chaque section a sa propre ressource : une section masquée ne charge rien.
        {move || match section.get().as_str() {
            "mesures" => view! { <Mesures/> }.into_any(),
            "certifications" => view! { <Certifications/> }.into_any(),
            _ => view! { <Regles/> }.into_any(),
        }}
    }
}

// ── Règles ─────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Regles() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let regles = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_regles().await }
    });
    view! {
        {move || match regles.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des règles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regles.refetch())/> }.into_any(),
            Some(Ok(r)) => view! { <FormulaireRegles r=r version=version/> }.into_any(),
        }}
    }
}

#[component]
fn FormulaireRegles(r: ReglesDto, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let b = brouillon_depuis_regles(&r);
    let lue = r.version;
    let retard = RwSignal::new(b.retard.clone());
    let gel = RwSignal::new(b.gel.clone());
    let j1 = RwSignal::new(b.rappel_j1.clone());
    let j2 = RwSignal::new(b.rappel_j2.clone());
    let correction = RwSignal::new(b.correction_propres_eleves);
    let anonymat = RwSignal::new(b.anonymat_defaut);
    let simulation = RwSignal::new(b.simulation_dnb_familles);
    let copie = RwSignal::new(b.copie_convocation_majeur);
    let erreur = RwSignal::new(None::<String>);
    let peut = Memo::new(move |_| moteur.get().a("examens.parametrer"));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = BrouillonRegles {
            retard: retard.get_untracked(),
            correction_propres_eleves: correction.get_untracked(),
            anonymat_defaut: anonymat.get_untracked(),
            gel: gel.get_untracked(),
            simulation_dnb_familles: simulation.get_untracked(),
            copie_convocation_majeur: copie.get_untracked(),
            rappel_j1: j1.get_untracked(),
            rappel_j2: j2.get_untracked(),
        };
        match valider_regles(&b, lue) {
            Err(m) => erreur.set(Some(m)),
            Ok(m) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client().examens_regles_maj(&m).await?;
                    Ok("Règles enregistrées.".to_string())
                });
            }
        }
    };
    view! {
        <section aria-labelledby="exa-regles">
            <h2 id="exa-regles" class="vs-section-titre">"Règles de l'établissement"</h2>
            {move || (!peut.get()).then(|| view! {
                <Alerte niveau=Niveau::Info titre="Lecture seule : seule la direction modifie ces règles."/>
            })}
            <RetourEcriture ecriture=ecriture/>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="exa-r-retard" libelle="Retard admis à l'épreuve (minutes)" valeur=retard genre="number"
                    desactive=Signal::derive(move || !peut.get()) aide="Au-delà, le candidat n'est plus admis en salle."/>
                <ChampTexte id="exa-r-gel" libelle="Gel du sujet (jours avant l'épreuve)" valeur=gel genre="number"
                    desactive=Signal::derive(move || !peut.get()) aide="Après ce délai, le sujet ne se modifie plus."/>
                <Case id="exa-r-correction" libelle="Les professeurs peuvent corriger les copies de leurs propres élèves" coche=correction
                    desactive=Signal::derive(move || !peut.get())/>
                <Case id="exa-r-anonymat" libelle="Copies anonymes par défaut" coche=anonymat desactive=Signal::derive(move || !peut.get())/>
                <Case id="exa-r-simulation" libelle="Montrer aux familles les simulations de brevet" coche=simulation
                    desactive=Signal::derive(move || !peut.get())/>
                <Case id="exa-r-copie" libelle="Envoyer aussi la convocation à l'élève majeur" coche=copie desactive=Signal::derive(move || !peut.get())/>
                <ChampTexte id="exa-r-j1" libelle="Premier rappel de signature (jours avant)" valeur=j1 genre="number"
                    desactive=Signal::derive(move || !peut.get())/>
                <ChampTexte id="exa-r-j2" libelle="Second rappel de signature (jours avant)" valeur=j2 genre="number"
                    desactive=Signal::derive(move || !peut.get())/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || peut.get().then(|| view! {
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer les règles"</Bouton>
                })}
            </form>
        </section>
    }
}

// ── Mesures d'aménagement ──────────────────────────────────────────────────────────────────────

#[component]
fn Mesures() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let archivees = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let a = archivees.get();
        async move { session_web::client().examens_mesures(a).await }
    });
    let charger = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session_web::client().examens_mesures_charger().await?;
            Ok(if r.ajoutes == 0 {
                "Toutes les mesures usuelles sont déjà chargées.".to_string()
            } else {
                format!("{} mesure(s) chargée(s).", r.ajoutes)
            })
        });
    });
    view! {
        <section aria-labelledby="exa-mesures">
            <h2 id="exa-mesures" class="vs-section-titre">"Mesures d'aménagement"</h2>
            <p class="texte-attenue">"Le catalogue des mesures qu'un examen peut accorder (temps majoré, salle séparée…). Aucun diagnostic n'y figure."</p>
            <RetourEcriture ecriture=ecriture/>
            <Case id="exa-m-archivees" libelle="Afficher aussi les mesures archivées" coche=archivees/>
            {move || moteur.get().a("examens.session_gerer").then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=charger>"Charger les mesures usuelles"</Bouton>
            })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des mesures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune mesure" message="Aucune mesure n'est chargée. « Charger les mesures usuelles » ajoute le catalogue de départ."/>
                }.into_any(),
                Some(Ok(l)) => view! { <ListeMesures l=l ecriture=ecriture/> }.into_any(),
            }}
            {move || moteur.get().a("examens.session_gerer").then(|| view! { <AjoutMesure ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn ListeMesures(l: Vec<MesureRefDto>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <ul class="jvs-liste">
            {l.into_iter().map(|m| {
                let id = m.id;
                let archive = m.archive;
                let lib = m.libelle.clone();
                view! {
                    <li class="jvs-ligne exa-ligne">
                        <h3 class="exa-ligne__titre">{m.libelle.clone()}</h3>
                        {archive.then(|| view! { <Badge libelle="Archivée" ton=TonEtat::Neutre/> })}
                        <p class="texte-attenue">{format!("{} · {}", libelle_famille(&m.famille), libelle_unite(&m.parametre_unite))}</p>
                        {move || moteur.get().a("examens.session_gerer").then(|| {
                            let lib = lib.clone();
                            view! {
                                <Bouton variante=Variante::Secondaire
                                    libelle_accessible=format!("{} : {lib}", if archive { "Rétablir" } else { "Archiver" })
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session_web::client().examens_mesure_archiver(id, !archive).await?;
                                        Ok(if archive { "Mesure rétablie." } else { "Mesure archivée." }.to_string())
                                    }))>{if archive { "Rétablir" } else { "Archiver" }}</Bouton>
                            }
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn AjoutMesure(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let famille = RwSignal::new("temps".to_string());
    let unite = RwSignal::new("aucun".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = BrouillonMesure {
            code: code.get_untracked(),
            libelle: libelle.get_untracked(),
            famille: famille.get_untracked(),
            unite: unite.get_untracked(),
        };
        match valider_mesure(&b) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client().examens_mesure_ajouter(&n).await?;
                    code.set(String::new());
                    libelle.set(String::new());
                    Ok("Mesure ajoutée.".to_string())
                });
            }
        }
    };
    view! {
        <h3 class="vs-section-titre">"Ajouter une mesure"</h3>
        <form class="exa-formulaire" on:submit=soumettre novalidate=true>
            <ChampTexte id="exa-m-code" libelle="Code" valeur=code requis=true
                aide="Lettres minuscules, chiffres et « _ ». Ne change plus ensuite."/>
            <ChampTexte id="exa-m-libelle" libelle="Libellé" valeur=libelle requis=true/>
            <Selection id="exa-m-famille" libelle="Famille" valeur=famille options=options_famille() requis=true/>
            <Selection id="exa-m-unite" libelle="Paramètre" valeur=unite options=options_unite() requis=true/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter la mesure"</Bouton>
        </form>
    }
}

// ── Certifications ─────────────────────────────────────────────────────────────────────────────

#[component]
fn Certifications() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_certifications().await }
    });
    let charger = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session_web::client()
                .examens_certifications_charger()
                .await?;
            Ok(if r.ajoutes == 0 {
                "Toutes les certifications usuelles sont déjà chargées.".to_string()
            } else {
                format!("{} certification(s) chargée(s).", r.ajoutes)
            })
        });
    });
    view! {
        <section aria-labelledby="exa-certifs">
            <h2 id="exa-certifs" class="vs-section-titre">"Certifications"</h2>
            <p class="texte-attenue">"Pix, attestations de sécurité routière, savoir nager, PSC1 et certifications propres à l'établissement."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || moteur.get().a("examens.parametrer").then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=charger>"Charger les certifications usuelles"</Bouton>
            })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des certifications…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune certification" message="Aucune certification n'est chargée."/>
                }.into_any(),
                Some(Ok(l)) => view! { <ListeCertifications l=l ecriture=ecriture/> }.into_any(),
            }}
            {move || moteur.get().a("examens.parametrer").then(|| view! { <AjoutCertification ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn ListeCertifications(l: Vec<CertificationDto>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <ul class="jvs-liste">
            {trier_certifications(&l).into_iter().map(|c| {
                let id = c.id;
                let archive = c.archive;
                let lib = c.libelle.clone();
                view! {
                    <li class="jvs-ligne exa-ligne">
                        <h3 class="exa-ligne__titre">{c.libelle.clone()}</h3>
                        {archive.then(|| view! { <Badge libelle="Archivée" ton=TonEtat::Neutre/> })}
                        <p class="texte-attenue">{libelle_nature_certification(&c.nature)}</p>
                        {move || moteur.get().a("examens.parametrer").then(|| {
                            let lib = lib.clone();
                            view! {
                                <Bouton variante=Variante::Secondaire
                                    libelle_accessible=format!("{} : {lib}", if archive { "Rétablir" } else { "Archiver" })
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session_web::client().examens_certification_archiver(id, !archive).await?;
                                        Ok(if archive { "Certification rétablie." } else { "Certification archivée." }.to_string())
                                    }))>{if archive { "Rétablir" } else { "Archiver" }}</Bouton>
                            }
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn AjoutCertification(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new("libre".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = BrouillonCertification {
            code: code.get_untracked(),
            libelle: libelle.get_untracked(),
            nature: nature.get_untracked(),
        };
        match valider_certification(&b) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_certification_ajouter(&n)
                        .await?;
                    code.set(String::new());
                    libelle.set(String::new());
                    Ok("Certification ajoutée.".to_string())
                });
            }
        }
    };
    view! {
        <h3 class="vs-section-titre">"Ajouter une certification"</h3>
        <form class="exa-formulaire" on:submit=soumettre novalidate=true>
            <ChampTexte id="exa-c-code" libelle="Code" valeur=code requis=true
                aide="Lettres minuscules, chiffres et « _ ». Ne change plus ensuite."/>
            <ChampTexte id="exa-c-libelle" libelle="Libellé" valeur=libelle requis=true/>
            <Selection id="exa-c-nature" libelle="Nature" valeur=nature options=options_nature_certification() requis=true/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter la certification"</Bouton>
        </form>
    }
}
