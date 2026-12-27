//! Sections CPGE de `/web/postbac` (lot PBA4) : convention avec l'université, inscriptions parallèles et alerte, trinômes de colle,
//! colloscope (proposition par rotation, publication par une personne) et crédits annuels décidés par une instance.

use chrono::NaiveDate;
use ent_web_api::{Choix, ConventionCpge, OffreRotation, ReferencesPostbac};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    creneau_paris_vers_utc, etiquette_colloscope, libelle_etat_colloscope, membres_valides,
    ton_colloscope,
};
use super::{etiquette, options};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SectionsCpge(unite: Uuid, refs: ReferencesPostbac) -> impl IntoView {
    let Some(annee) = refs.annee_courante_id else {
        return view! { <Alerte niveau=Niveau::Info titre="Aucune année scolaire courante : les sections CPGE attendent son ouverture."/> }.into_any();
    };
    let etudiants =
        LocalResource::new(move || async move { session::client().postbac_etudiants(unite).await });
    view! {
        {move || match etudiants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la CPGE…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etudiants.refetch())/> }.into_any(),
            Some(Ok(e)) => view! { <Cpge unite=unite annee=annee refs=refs.clone() etudiants=e/> }.into_any(),
        }}
    }
    .into_any()
}

#[component]
fn Cpge(unite: Uuid, annee: Uuid, refs: ReferencesPostbac, etudiants: Vec<Choix>) -> impl IntoView {
    view! {
        <Conventions unite=unite/>
        <super::cpge_suite::SectionsCpgeSuite unite=unite annee=annee etudiants=etudiants.clone() agents=refs.agents.clone()/>
        <Inscriptions unite=unite annee=annee etudiants=etudiants.clone()/>
        <Trinomes unite=unite annee=annee etudiants=etudiants.clone()/>
        <Colloscopes unite=unite annee=annee refs=refs/>
        <Credits annee=annee etudiants=etudiants/>
    }
}

#[component]
fn Conventions(unite: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().cpge_conventions(unite).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let universite = RwSignal::new(String::new());
    let uai = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = du.get_untracked().trim().parse::<NaiveDate>() else {
            erreur.set(Some("Début au format AAAA-MM-JJ.".to_string()));
            return;
        };
        let fin = au.get_untracked();
        let fin = if fin.trim().is_empty() {
            None
        } else if let Ok(f) = fin.trim().parse::<NaiveDate>() {
            Some(f)
        } else {
            erreur.set(Some("Fin au format AAAA-MM-JJ.".to_string()));
            return;
        };
        erreur.set(None);
        let (u, i) = (universite.get_untracked(), uai.get_untracked());
        ecr.lancer(async move {
            session::client()
                .cpge_enregistrer_convention(unite, u.trim(), &i, d, fin)
                .await?;
            Ok("Convention enregistrée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-conv">
            <h2 id="cp-conv" class="vs-section-titre">"Convention avec l'université"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune convention" message="La convention est obligatoire pour une CPGE d'un lycée public."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|c: ConventionCpge| view! {
                        <li>{c.universite_libelle}" : du "{c.du.to_string()}{c.au.map(|a| format!(" au {a}"))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
            <details>
                <summary>"Enregistrer une convention"</summary>
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    <ChampTexte id="cp-univ" libelle="Université" valeur=universite requis=true/>
                    <ChampTexte id="cp-univ-uai" libelle="UAI de l'université" valeur=uai aide="Facultatif."/>
                    <ChampTexte id="cp-conv-du" libelle="Début" valeur=du requis=true aide="AAAA-MM-JJ"/>
                    <ChampTexte id="cp-conv-au" libelle="Fin" valeur=au aide="Facultatif, AAAA-MM-JJ."/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Enregistrer"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn Inscriptions(unite: Uuid, annee: Uuid, etudiants: Vec<Choix>) -> impl IntoView {
    let conventions =
        LocalResource::new(move || async move { session::client().cpge_conventions(unite).await });
    let alerte = LocalResource::new(move || async move {
        session::client().cpge_non_inscrits(unite, annee).await
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| alerte.refetch()));
    let eleve = RwSignal::new(String::new());
    let convention = RwSignal::new(String::new());
    let inscrit = RwSignal::new(String::new());
    let numero = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let opts = options(&etudiants);
    let noms = etudiants.clone();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(e), Ok(c)) = (
            eleve.get_untracked().parse::<Uuid>(),
            convention.get_untracked().parse::<Uuid>(),
        ) else {
            erreur.set(Some("Choisissez l'étudiant et la convention.".to_string()));
            return;
        };
        let date = inscrit.get_untracked();
        let date = if date.trim().is_empty() {
            None
        } else if let Ok(d) = date.trim().parse::<NaiveDate>() {
            Some(d)
        } else {
            erreur.set(Some("Date d'inscription au format AAAA-MM-JJ.".to_string()));
            return;
        };
        erreur.set(None);
        let n = numero.get_untracked();
        ecr.lancer(async move {
            session::client()
                .cpge_declarer_inscription(e, annee, c, date, &n)
                .await?;
            Ok("Inscription parallèle enregistrée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-insc">
            <h2 id="cp-insc" class="vs-section-titre">"Inscriptions à l'université"</h2>
            {move || match alerte.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| alerte.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun étudiant en retard d'inscription (le contrôle porte sur la période après le 31 décembre)."</p> }.into_any(),
                Some(Ok(l)) => {
                    let n = noms.clone();
                    view! {
                        <Alerte niveau=Niveau::Avertissement titre=format!("{} étudiant(s) non inscrit(s) à l'université", l.len())/>
                        <ul>{l.into_iter().map(|e| view! {
                            <li>{etiquette(&n, e.eleve_id)}" "<Badge libelle=if e.declaree { "déclarée, à confirmer" } else { "aucune déclaration" }/></li>
                        }).collect_view()}</ul>
                    }.into_any()
                }
            }}
            <details>
                <summary>"Déclarer ou confirmer une inscription"</summary>
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    <Selection id="cp-insc-eleve" libelle="Étudiant" valeur=eleve options=opts.clone() requis=true/>
                    {move || match conventions.get() {
                        Some(Ok(l)) => {
                            let o = l.into_iter().map(|c| (c.id.to_string(), format!("{} (depuis {})", c.universite_libelle, c.du))).collect();
                            view! { <Selection id="cp-insc-conv" libelle="Convention" valeur=convention options=o requis=true/> }.into_any()
                        }
                        _ => ().into_any(),
                    }}
                    <ChampTexte id="cp-insc-date" libelle="Date d'inscription confirmée" valeur=inscrit aide="Facultatif, AAAA-MM-JJ ; vide : seulement déclarée."/>
                    <ChampTexte id="cp-insc-num" libelle="Numéro étudiant" valeur=numero aide="Facultatif (4 à 20 caractères)."/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Enregistrer"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn Trinomes(unite: Uuid, annee: Uuid, etudiants: Vec<Choix>) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().cpge_trinomes(unite, annee).await },
        );
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let numero = RwSignal::new(String::new());
    let (a, b, c) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreur = RwSignal::new(None::<String>);
    let opts = options(&etudiants);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(n) = numero.get_untracked().trim().parse::<i16>() else {
            erreur.set(Some("Numéro de trinôme : un nombre de 1 à 99.".to_string()));
            return;
        };
        let membres: Vec<Uuid> = [a, b, c]
            .iter()
            .filter_map(|s| s.get_untracked().parse::<Uuid>().ok())
            .collect();
        if let Err(m) = membres_valides(&membres) {
            erreur.set(Some(m));
            return;
        }
        erreur.set(None);
        ecr.lancer(async move {
            session::client()
                .cpge_creer_trinome(unite, annee, n, &membres)
                .await?;
            Ok("Trinôme créé.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-tri">
            <h2 id="cp-tri" class="vs-section-titre">"Trinômes de colle"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun trinôme" message="Un étudiant n'est jamais dans deux trinômes en même temps."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|t| view! {
                        <li><strong>{format!("Trinôme {}", t.numero)}</strong>" : "{t.membres.into_iter().map(|m| m.libelle).collect::<Vec<_>>().join(", ")}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
            <details>
                <summary>"Constituer un trinôme"</summary>
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    <ChampTexte id="cp-tri-num" libelle="Numéro" valeur=numero requis=true inputmode="numeric"/>
                    <Selection id="cp-tri-a" libelle="Premier étudiant" valeur=a options=opts.clone() requis=true/>
                    <Selection id="cp-tri-b" libelle="Deuxième étudiant" valeur=b options=opts.clone() requis=true/>
                    <Selection id="cp-tri-c" libelle="Troisième étudiant (facultatif)" valeur=c options=opts/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Créer le trinôme"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn Colloscopes(unite: Uuid, annee: Uuid, refs: ReferencesPostbac) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().cpge_colloscopes(unite, annee).await
    });
    let trinomes =
        LocalResource::new(
            move || async move { session::client().cpge_trinomes(unite, annee).await },
        );
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-colo">
            <h2 id="cp-colo" class="vs-section-titre">"Colloscope"</h2>
            <p>"Une proposition n'est visible de personne tant qu'une personne ne l'a pas publiée. La publication remplace la version précédente et annule ses colles à venir."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun colloscope" message="Proposez une rotation ci-dessous."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|c| {
                        let (id, propose) = (c.id, c.etat == "propose");
                        view! {
                            <li>
                                {etiquette_colloscope(c.version, &c.origine)}" "
                                <Badge libelle=libelle_etat_colloscope(&c.etat) ton=ton_colloscope(&c.etat)/>
                                {propose.then(|| view! {
                                    <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                        ecr.lancer(async move {
                                            session::client().cpge_publier_colloscope(id).await?;
                                            Ok("Colloscope publié.".to_string())
                                        });
                                    })>"Publier"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
            {move || match trinomes.get() {
                Some(Ok(t)) if !t.is_empty() => view! { <Rotation unite=unite annee=annee trinomes=t.into_iter().map(|x| x.id).collect() refs=refs.clone() ecriture=ecr/> }.into_any(),
                _ => view! { <p>"Constituez d'abord des trinômes pour proposer une rotation."</p> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Rotation(
    unite: Uuid,
    annee: Uuid,
    trinomes: Vec<Uuid>,
    refs: ReferencesPostbac,
    ecriture: Ecriture,
) -> impl IntoView {
    let matiere = RwSignal::new(String::new());
    let colleur = RwSignal::new(String::new());
    let creneau = RwSignal::new(String::new());
    let duree = RwSignal::new("60".to_string());
    let semaines = RwSignal::new("8".to_string());
    let erreur = RwSignal::new(None::<String>);
    let (opts_m, opts_c) = (options(&refs.matieres), options(&refs.agents));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(m), Ok(c)) = (
            matiere.get_untracked().parse::<Uuid>(),
            colleur.get_untracked().parse::<Uuid>(),
        ) else {
            erreur.set(Some("Choisissez la matière et le colleur.".to_string()));
            return;
        };
        let Some(debut) = creneau_paris_vers_utc(&creneau.get_untracked()) else {
            erreur.set(Some(
                "Créneau au format AAAA-MM-JJ HH:MM (heure de Paris).".to_string(),
            ));
            return;
        };
        let (Ok(d), Ok(s)) = (
            duree.get_untracked().trim().parse::<i32>(),
            semaines.get_untracked().trim().parse::<u32>(),
        ) else {
            erreur.set(Some(
                "Durée et nombre de semaines : des nombres.".to_string(),
            ));
            return;
        };
        if !(15..=240).contains(&d) || !(1..=60).contains(&s) {
            erreur.set(Some(
                "Durée de 15 à 240 minutes, de 1 à 60 semaines.".to_string(),
            ));
            return;
        }
        erreur.set(None);
        let t = trinomes.clone();
        ecriture.lancer(async move {
            let offre = OffreRotation {
                matiere_id: m,
                colleur_agent_id: c,
                creneau_debut: debut,
                duree_minutes: d,
            };
            session::client()
                .cpge_proposer_rotation(unite, annee, &t, &[offre], s)
                .await?;
            Ok("Proposition de colloscope enregistrée (non publiée).".to_string())
        });
    };
    view! {
        <details>
            <summary>"Proposer une rotation"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="cp-rot-mat" libelle="Matière" valeur=matiere options=opts_m requis=true/>
                <Selection id="cp-rot-col" libelle="Colleur" valeur=colleur options=opts_c requis=true/>
                <ChampTexte id="cp-rot-cre" libelle="Première colle (heure de Paris)" valeur=creneau requis=true aide="AAAA-MM-JJ HH:MM ; les semaines suivantes tombent le même jour et à la même heure."/>
                <ChampTexte id="cp-rot-dur" libelle="Durée (minutes)" valeur=duree inputmode="numeric"/>
                <ChampTexte id="cp-rot-sem" libelle="Nombre de semaines" valeur=semaines inputmode="numeric"/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Proposer"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Credits(annee: Uuid, etudiants: Vec<Choix>) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let credits = RwSignal::new("60".to_string());
    let instance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let actuel = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e.parse::<Uuid>() {
                Ok(e) => session::client().cpge_credits(e, annee).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| actuel.refetch()));
    let opts = options(&etudiants);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(e), Ok(c)) = (
            eleve.get_untracked().parse::<Uuid>(),
            credits.get_untracked().trim().parse::<i16>(),
        ) else {
            erreur.set(Some(
                "Choisissez l'étudiant et indiquez un nombre de crédits.".to_string(),
            ));
            return;
        };
        if !(0..=60).contains(&c) {
            erreur.set(Some(
                "Les crédits d'une année sont compris entre 0 et 60.".to_string(),
            ));
            return;
        }
        erreur.set(None);
        let i = instance.get_untracked();
        ecr.lancer(async move {
            session::client()
                .cpge_attribuer_credits(e, annee, c, i.trim())
                .await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-cred">
            <h2 id="cp-cred" class="vs-section-titre">"Crédits de l'année"</h2>
            <p>"Les crédits sont décidés par une instance (conseil de classe) ; rien n'est calculé automatiquement."</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="cp-cred-eleve" libelle="Étudiant" valeur=eleve options=opts requis=true/>
                {move || match actuel.get() {
                    Some(Ok(Some(Some(c)))) => view! { <p>"Décision en vigueur : "<strong>{c}</strong>" crédits."</p> }.into_any(),
                    Some(Ok(Some(None))) => view! { <p>"Aucune décision pour cette année."</p> }.into_any(),
                    _ => ().into_any(),
                }}
                <ChampTexte id="cp-cred-nb" libelle="Crédits (0 à 60)" valeur=credits requis=true inputmode="numeric"/>
                <ChampTexte id="cp-cred-inst" libelle="Instance qui décide" valeur=instance requis=true aide="Par exemple : conseil de classe du 2e semestre."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Enregistrer la décision"</Bouton>
                </div>
            </form>
        </section>
    }
}
