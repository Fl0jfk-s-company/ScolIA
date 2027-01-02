//! **Sorties au portail** (`/web/portail`, socle 14) : demandes exceptionnelles à décider, contrôle d'un élève qui
//! sort, et remise d'un élève à une personne autorisée.

use ent_types::accueil::RemiseSaisieDto;
use ent_types::sorties_portail::{
    ControleApresCoupDto, DemandeSortiePortailDto, DepartSaisieDto, RestrictionSaisieDto,
    SortieImperieuseSaisieDto,
};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::eleve::ChoixEleve;
use super::modele::{creneau_du_moment, libelle, MOTIFS_REMISE};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue, maintenant};

fn libelle_verdict(v: &str) -> &'static str {
    if v == "autorisee" {
        "Sortie autorisée"
    } else {
        "Sortie refusée"
    }
}

const CRENEAUX: [(&str, &str); 3] = [("matin", "Matin"), ("midi", "Midi"), ("soir", "Soir")];

#[component]
pub fn PagePortail() -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = Memo::new(move |_| moteur.get().a("sorties.gerer"));
    let controler = Memo::new(move |_| moteur.get().a("sorties.controler"));
    let remettre = Memo::new(move |_| moteur.get().a("accueil.remise"));
    view! {
        <Title text="Sorties au portail"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Sorties au portail".to_string()
            sous_titre="Contrôler une sortie, décider les demandes, remettre un élève à une personne autorisée.".to_string()
        >
            {move || gerer.get().then(|| view! { <LienBouton href=navigation::REGLES_SORTIE variante=Variante::Secondaire>"Règles de sortie"</LienBouton> })}
        </EnTetePage>
        {move || controler.get().then(|| view! { <Controle/> <Carte/> })}
        {move || (controler.get() || gerer.get()).then(|| view! { <DuJour controler=controler.get_untracked()/> })}
        {move || (controler.get() || gerer.get()).then(|| view! { <Restrictions gerer=gerer.get_untracked()/> })}
        <Depart/>
        {move || gerer.get().then(|| view! { <Demandes/> })}
        {move || remettre.get().then(|| view! { <Remise/> })}
        {move || moteur.get().a("accueil.registre").then(|| view! { <RemisesRecentes/> })}
    }
}

#[component]
fn Controle() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let creneau = RwSignal::new("midi".to_string());
    Effect::new(move |_| creneau.set(creneau_du_moment(maintenant()).to_string()));
    let verdict = RwSignal::new(None::<(String, String)>);
    let du_jour = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().controles_sortie(aujourdhui()).await }
    });
    let controler = move |_| {
        let Some((e, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let c = creneau.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().controler_sortie(e, &c).await?;
            verdict.try_set(Some((r.verdict.clone(), r.motif.clone())));
            Ok("Contrôle enregistré.".to_string())
        });
    };
    let jour_passe = RwSignal::new(String::new());
    let heure_passee = RwSignal::new(String::new());
    let motif_saisie = RwSignal::new(String::new());
    Effect::new(move |_| jour_passe.set(aujourdhui().to_string()));
    let saisir_apres_coup = move |_| {
        let Some((e, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let Ok(jour) = jour_passe.get_untracked().parse() else {
            ecriture
                .erreur
                .set(Some("Indiquez le jour du passage.".into()));
            return;
        };
        let b = ControleApresCoupDto {
            eleve_id: e,
            creneau: creneau.get_untracked(),
            jour,
            heure: heure_passee.get_untracked(),
            motif: motif_saisie.get_untracked(),
        };
        ecriture.lancer(async move {
            let r = session::client().controle_apres_coup(&b).await?;
            verdict.try_set(Some((r.verdict.clone(), r.motif.clone())));
            motif_saisie.try_set(String::new());
            Ok("Passage enregistré.".to_string())
        });
    };
    view! {
        <section aria-labelledby="por-controle">
            <h2 id="por-controle" class="vs-section-titre">"Contrôler une sortie"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChoixEleve id="por-eleve" choisi=eleve/>
            <Selection id="por-creneau" libelle="Créneau" valeur=creneau
                options={CRENEAUX.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(controler)>"Contrôler"</Bouton>
            </div>
            <details>
                <summary>"Saisir un passage après coup"</summary>
                <ChampTexte id="por-jour" libelle="Jour du passage" valeur=jour_passe genre="date"/>
                <ChampTexte id="por-heure" libelle="Heure du passage" valeur=heure_passee genre="time"/>
                <ChampTexte id="por-motif" libelle="Pourquoi la saisie est faite maintenant" valeur=motif_saisie/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(saisir_apres_coup)>
                    "Enregistrer ce passage"
                </Bouton>
            </details>
            {move || verdict.get().map(|(v, m)| view! {
                <Alerte niveau=if v.starts_with("autoris") { Niveau::Succes } else { Niveau::Erreur } titre={libelle_verdict(&v).to_string()}>{m}</Alerte>
            })}
            {move || match du_jour.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <h3>"Contrôles du jour"</h3>
                    <ul>{l.into_iter().map(|c| view! {
                        <li>{format!("{} · {} · {}", c.eleve_label.unwrap_or_else(|| "Élève".into()), libelle(&CRENEAUX, &c.creneau), libelle_verdict(&c.verdict))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| du_jour.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Demandes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().demandes_sortie().await }
    });
    view! {
        <section aria-labelledby="por-demandes">
            <h2 id="por-demandes" class="vs-section-titre">"Demandes à décider"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à décider" message="Aucune demande de sortie en attente."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|d| view! { <Demande d=d ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Demande(d: DemandeSortiePortailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let note = RwSignal::new(String::new());
    let decider = move |accepter: bool| {
        let n = note.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .decider_demande_sortie(id, accepter, n.trim())
                .await?;
            Ok(if accepter {
                "Demande acceptée."
            } else {
                "Demande refusée."
            }
            .to_string())
        });
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{d.eleve_label.clone().unwrap_or_else(|| "Élève".into())}</strong>
                {format!(" · {} · {}", date_longue(d.jour), libelle(&CRENEAUX, &d.creneau))}
            </p>
            <p class="dis-texte">{d.motif.clone()}</p>
            <ChampTexte id=format!("por-note-{id}") libelle="Note (facultatif)" valeur=note/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| decider(true))>"Accepter"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider(false))>"Refuser"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn Remise() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let personne = RwSignal::new(String::new());
    let motif = RwSignal::new("fin_de_journee".to_string());
    let piece = RwSignal::new(false);
    let autorisees = LocalResource::new(move || {
        let e = eleve.get();
        let _ = version.get();
        async move {
            match e {
                Some((id, _)) => session::client().personnes_autorisees(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let remettre = move |_| {
        let (Some((e, _)), Ok(p)) = (
            eleve.get_untracked(),
            Uuid::parse_str(&personne.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez l'élève et la personne.".into()));
            return;
        };
        let b = RemiseSaisieDto {
            eleve_id: e,
            personne_id: p,
            motif: motif.get_untracked(),
            piece_verifiee: piece.get_untracked(),
        };
        ecriture.lancer(async move {
            let r = session::client().remettre_eleve(&b).await?;
            Ok(if r.issue == "remis" {
                "Élève remis."
            } else {
                "Remise refusée : la personne ou la pièce ne le permet pas."
            }
            .to_string())
        });
    };
    view! {
        <section aria-labelledby="por-remise">
            <h2 id="por-remise" class="vs-section-titre">"Remettre un élève à une personne"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChoixEleve id="rem-eleve" choisi=eleve/>
            {move || match autorisees.get() {
                Some(Ok(Some(p))) => view! {
                    {(!p.interdites.is_empty() || p.interdiction_sans_cible).then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Interdiction à vérifier">
                            {p.interdites.iter().map(|x| format!("{} {}", x.prenom, x.nom)).collect::<Vec<_>>().join(", ")}
                        </Alerte>
                    })}
                    <Selection id="rem-personne" libelle="Personne autorisée" valeur=personne
                        options={std::iter::once((String::new(), "Choisir…".to_string()))
                            .chain(p.autorisees.iter().map(|x| {
                                let lien = x.relation.clone().map(|r| format!(" ({r})")).unwrap_or_default();
                                (x.personne_id.to_string(), format!("{} {}{lien}", x.prenom, x.nom))
                            }))
                            .collect::<Vec<_>>()}/>
                    <Selection id="rem-motif" libelle="Motif" valeur=motif
                        options={MOTIFS_REMISE.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                    <Case id="rem-piece" libelle="Pièce d'identité vue" coche=piece/>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Primaire on_click=Callback::new(remettre)>"Remettre l'élève"</Bouton>
                    </div>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| autorisees.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

/// Contrôle par la carte : le numéro lu (ou saisi) désigne l'élève.
#[component]
fn Carte() -> impl IntoView {
    let numero = RwSignal::new(String::new());
    let creneau = RwSignal::new("midi".to_string());
    Effect::new(move |_| creneau.set(creneau_du_moment(maintenant()).to_string()));
    let resultat = RwSignal::new(None::<(String, String, String)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| numero.set(String::new())));
    let controler = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let n = numero.get_untracked();
        if n.trim().is_empty() {
            ecriture.manque("Indiquez le nom.");
            return;
        }
        let c = creneau.get_untracked();
        resultat.set(None);
        ecriture.lancer(async move {
            let r = session::client().controler_carte(n.trim(), &c).await?;
            resultat.try_set(Some((
                r.verdict.clone(),
                r.eleve_label.unwrap_or_default(),
                r.motif.clone(),
            )));
            Ok("Contrôle enregistré.".to_string())
        });
    };
    view! {
        <section aria-labelledby="por-carte">
            <h2 id="por-carte" class="vs-section-titre">"Contrôler par la carte"</h2>
            <RetourEcriture ecriture=ecriture/>
            <form on:submit=controler novalidate=true>
                <ChampTexte id="por-numero" libelle="Numéro de carte (lecteur ou saisie)" valeur=numero/>
                <Selection id="por-carte-creneau" libelle="Créneau" valeur=creneau
                    options={CRENEAUX.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <div class="dis-actions">
                    <Bouton soumettre=true variante=Variante::Primaire>"Contrôler la carte"</Bouton>
                </div>
            </form>
            {move || resultat.get().map(|(v, nom, m)| view! {
                <Alerte niveau=if v.starts_with("autoris") { Niveau::Succes } else { Niveau::Erreur }
                    titre={format!("{nom} : {}", libelle_verdict(&v))}>{m}</Alerte>
            })}
        </section>
    }
}

/// Sorties exceptionnelles acceptées aujourd'hui : départ, retour, et la sortie impérieuse de la direction.
#[component]
fn DuJour(controler: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sorties_du_jour().await }
    });
    view! {
        <section aria-labelledby="por-jour">
            <h2 id="por-jour" class="vs-section-titre">"Sorties exceptionnelles du jour"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune sortie acceptée aujourd'hui."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|d| {
                        let id = d.id;
                        let pointer = move |retour: bool| ecriture.lancer(async move {
                            session::client().pointer_sortie(id, retour).await?;
                            Ok(if retour { "Retour noté." } else { "Départ noté." }.to_string())
                        });
                        let etat = if d.revenu { "revenu" } else if d.sortie { "parti" } else { "attendu" };
                        view! {
                            <li>
                                {format!("{} · {} · {etat}{} ", d.eleve_label, libelle(&CRENEAUX, &d.creneau), if d.imperieuse { " · impérieuse" } else { "" })}
                                {(controler && !d.sortie).then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer(false))>"Parti"</Bouton> })}
                                {(controler && d.sortie && !d.revenu).then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer(true))>"Revenu"</Bouton> })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
            <Anticipees/>
            <Imperieuse version=version/>
        </section>
    }
}

/// Journées écourtées par l'emploi du temps : qui peut partir plus tôt, qui reste.
#[component]
fn Anticipees() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().sorties_anticipees().await });
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <h3>"Cours annulés en fin de journée"</h3>
            <ul>{l.into_iter().map(|s| view! {
                <li>{match s.peut_sortir_a {
                    Some(h) => format!("{} · peut sortir à {}", s.eleve_label, h.format("%H:%M")),
                    None => format!("{} · reste jusqu'à {}", s.eleve_label, s.fin_prevue.format("%H:%M")),
                }}</li>
            }).collect_view()}</ul>
        })}
    }
}

/// Nécessité impérieuse : direction ; le serveur refuse les autres.
#[component]
fn Imperieuse(version: RwSignal<u32>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let creneau = RwSignal::new("midi".to_string());
    let motif = RwSignal::new(String::new());
    let appel = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let envoyer = move |_| {
        let Some((e, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let b = SortieImperieuseSaisieDto {
            eleve_id: e,
            creneau: creneau.get_untracked(),
            motif: motif.get_untracked(),
            appel_note: appel.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().sortie_imperieuse(&b).await?;
            Ok("Sortie autorisée, famille prévenue.".to_string())
        });
    };
    view! {
        <p><Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|v| *v = !*v))>"Nécessité impérieuse (direction)"</Bouton></p>
        <Show when=move || ouvert.get()>
            <RetourEcriture ecriture=ecriture/>
            <ChoixEleve id="imp-eleve" choisi=eleve/>
            <Selection id="imp-creneau" libelle="Créneau" valeur=creneau
                options={CRENEAUX.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
            <ChampTexte id="imp-motif" libelle="Motif" valeur=motif/>
            <ChampTexte id="imp-appel" libelle="Qui a été appelé (ou pourquoi personne)" valeur=appel/>
            <div class="dis-actions">
                <Bouton variante=Variante::Danger on_click=Callback::new(envoyer)>"Autoriser la sortie"</Bouton>
            </div>
        </Show>
    }
}

/// Restrictions de sortie en cours : pose, levée. Sans `sorties.gerer` : temporaire (48 h).
#[component]
fn Restrictions(gerer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().restrictions_sortie().await }
    });
    let poser = move |_| {
        let (Some((e, _)), Ok(d), Ok(a)) = (
            eleve.get_untracked(),
            du.get_untracked().parse(),
            au.get_untracked().parse(),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez l'élève et les dates.".into()));
            return;
        };
        let b = RestrictionSaisieDto {
            eleve_id: e,
            motif: motif.get_untracked(),
            du: d,
            au: a,
        };
        ecriture.lancer(async move {
            session::client().poser_restriction_sortie(&b).await?;
            Ok("Restriction posée.".to_string())
        });
    };
    view! {
        <section aria-labelledby="por-restr">
            <h2 id="por-restr" class="vs-section-titre">"Restrictions de sortie"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul>{l.into_iter().map(|r| {
                        let id = r.id;
                        let lever = Callback::new(move |_| ecriture.lancer(async move {
                            session::client().lever_restriction_sortie(id).await?;
                            Ok("Restriction levée.".to_string())
                        }));
                        view! {
                            <li>
                                {format!("{} · jusqu'au {}{} {} ", r.eleve_label, date_longue(r.au), if r.temporaire { " · à confirmer" } else { "" }, r.motif)}
                                {gerer.then(|| view! { <Bouton variante=Variante::Secondaire on_click=lever>"Lever"</Bouton> })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(_)) => view! { <p>"Aucune restriction en cours."</p> }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            }}
            <ChoixEleve id="res-eleve" choisi=eleve/>
            <ChampTexte id="res-motif" libelle="Motif" valeur=motif/>
            {gerer.then(|| view! {
                <ChampTexte id="res-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="res-au" libelle="Au" valeur=au genre="date"/>
            })}
            {(!gerer).then(|| view! { <p>"Restriction temporaire de 48 h, à confirmer par la vie scolaire."</p> })}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(poser)>"Poser une restriction"</Bouton>
            </div>
        </section>
    }
}

/// Un élève parti sans autorisation : tout personnel le signale, la vie scolaire et la famille sont prévenues.
#[component]
fn Depart() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let note = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| note.set(String::new())));
    let envoyer = Callback::new(move |_| {
        let Some((e, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let b = DepartSaisieDto {
            eleve_id: e,
            note: note.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().signaler_depart(&b).await?;
            Ok("Signalé : vie scolaire et famille prévenues.".to_string())
        });
    });
    view! {
        <section aria-labelledby="por-parti">
            <h2 id="por-parti" class="vs-section-titre">"Élève parti sans autorisation"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChoixEleve id="parti-eleve" choisi=eleve/>
            <ChampTexte id="parti-note" libelle="Ce que vous avez vu (facultatif)" valeur=note/>
            <div class="dis-actions">
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>"Signaler le départ"</Bouton>
            </div>
            <Confirmation ouvert=confirmer id="parti-confirmer" titre="Prévenir la famille ?"
                message="La vie scolaire et les responsables de l'élève sont prévenus." libelle_confirmer="Signaler" on_confirmer=envoyer/>
        </section>
    }
}

/// Registre des remises et des refus de la semaine (ACS-194).
#[component]
fn RemisesRecentes() -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        let au = chrono::Local::now().date_naive();
        session::client()
            .remises(au - chrono::Duration::days(6), au)
            .await
    });
    view! {
        <section aria-labelledby="por-registre">
            <h2 id="por-registre" class="vs-section-titre">"Remises des 7 derniers jours"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des remises…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune remise."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|r| view! {
                            <li>{format!(
                                "{} : {} à {} ({})",
                                r.a.with_timezone(&chrono::Local).format("%d/%m %H:%M"),
                                r.eleve_nom.unwrap_or_default(),
                                r.personne_nom.unwrap_or_default(),
                                if r.issue == "remis" { "remis" } else { "refusé" },
                            )}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
