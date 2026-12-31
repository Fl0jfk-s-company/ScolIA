//! Punitions (socle 13, lot D2) : donner, mes punitions, punitions à suivre par la vie scolaire.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Donner une punition | `/web/discipline/punitions/donner` (`?incident=` pour la rattacher à un incident) | `punitions.donner` |
//! | Mes punitions | `/web/discipline/punitions` | qui donne |
//! | À suivre (retenues manquées ou jamais planifiées) | `/web/discipline/punitions/a-suivre` | `discipline.retenues.gerer` |
//!
//! Règles d'écran : une punition **par élève**, jamais collective, chacune avec le motif que **sa** famille lira ;
//! le motif interne n'est jamais montré aux familles ; les natures admises, l'obligation du travail, le préavis des
//! retenues et le contrôle du motif sont décidés par le serveur, l'écran affiche son refus tel quel.

use ent_types::discipline_d2::{
    PunitionASuivreDto, PunitionDto, SeanceRetenueDto, TypePunitionDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use super::modele_d2::{
    actions_possibles, ajouter_eleve, corps_punition, est_retenue, fenetre_planning, jours_depuis,
    libelle_etat_punition, libelle_nature, libelle_seance, motif_recevable, places,
    seances_proposables, ton_etat_punition, EleveSaisi, SaisiePunition, ELEVES_MAX,
    MOTIF_FAMILLE_MAX,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

fn ton(code: &str) -> TonEtat {
    match ton_etat_punition(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        "mal" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

// ═══════════════════════════════════ Donner ═══════════════════════════════════

/// « Devoir supplémentaire (Devoir) » ; rien n'est ajouté quand le type porte déjà le nom de sa nature.
fn libelle_avec_nature(libelle: &str, nature: &str) -> String {
    if libelle.trim().to_lowercase() == nature.to_lowercase() {
        libelle.to_string()
    } else {
        format!("{libelle} ({nature})")
    }
}

#[component]
pub fn PageDonnerPunition() -> impl IntoView {
    let types =
        LocalResource::new(|| async { session::client().discipline_types_punition().await });
    let requete = use_query_map();
    let incident = move || {
        requete
            .read()
            .get("incident")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let remise = RwSignal::new(0u32);
    view! {
        <Title text="Donner une punition"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Donner une punition".to_string()
            sous_titre="Une punition par élève, avec le motif que sa famille lira. Jamais de punition collective.".to_string()
        >
            <LienBouton href="/web/discipline/punitions" variante=Variante::Secondaire>"Mes punitions"</LienBouton>
        </EnTetePage>
        {move || match types.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des types de punition…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| types.refetch())/>
            }.into_any(),
            Some(Ok(l)) => {
                let _ = remise.get();
                view! { <FormulairePunition types=l incident=incident() remise=remise/> }.into_any()
            }
        }}
    }
}

#[component]
fn FormulairePunition(
    types: Vec<TypePunitionDto>,
    incident: Option<Uuid>,
    remise: RwSignal<u32>,
) -> impl IntoView {
    let actifs: Vec<TypePunitionDto> = types.into_iter().filter(|t| t.actif).collect();
    if actifs.is_empty() {
        return view! {
            <EtatVide titre="Aucun type de punition"
                message="Le catalogue de l'établissement est vide : la direction doit d'abord le paramétrer."/>
        }
        .into_any();
    }
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir la punition…".to_string()))
            .chain(actifs.iter().map(|t| {
                (
                    t.id.to_string(),
                    libelle_avec_nature(&t.libelle, &libelle_nature(&t.nature)),
                )
            }))
            .collect();
    let defauts: Vec<(String, Option<i16>)> = actifs
        .iter()
        .map(|t| (t.id.to_string(), t.duree_defaut_minutes))
        .collect();
    let type_id = RwSignal::new(String::new());
    let eleves = RwSignal::new(Vec::<EleveSaisi>::new());
    let cle = RwSignal::new(0u32);
    let motif_interne = RwSignal::new(String::new());
    let travail = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let duree = RwSignal::new(String::new());
    let erreur_liste = RwSignal::new(None::<String>);
    let resultat = RwSignal::new(None::<Vec<(String, String)>>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));

    // Durée proposée par le type choisi (modifiable).
    Effect::new(move |_| {
        let t = type_id.get();
        if let Some((_, Some(d))) = defauts.iter().find(|(id, _)| *id == t) {
            duree.set(d.to_string());
        }
    });

    let envoyer = move |_| {
        let saisie = SaisiePunition {
            type_id: type_id.get(),
            eleves: eleves.get(),
            motif_interne: motif_interne.get(),
            travail: travail.get(),
            echeance: echeance.get(),
            duree: duree.get(),
            incident_id: incident,
        };
        let corps = match corps_punition(&saisie) {
            Ok(c) => c,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        let noms: Vec<(Uuid, String)> = saisie
            .eleves
            .iter()
            .map(|e| (e.eleve_id, e.nom.clone()))
            .collect();
        ecriture.lancer(async move {
            session::client()
                .discipline_donner_punitions(&corps)
                .await
                .map(|v| {
                    let lignes: Vec<(String, String)> = v
                        .iter()
                        .map(|p| {
                            let nom = noms
                                .iter()
                                .find(|(id, _)| *id == p.eleve_id)
                                .map(|(_, n)| n.clone())
                                .unwrap_or_default();
                            (
                                format!("{} — {}", p.numero, nom),
                                p.alertes_motif_interne.join(", "),
                            )
                        })
                        .collect();
                    resultat.set(Some(lignes));
                    remise.update(|n| *n += 1);
                    format!("{} punition(s) donnée(s).", v.len())
                })
        });
    };

    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || resultat.get().map(|l| view! {
            <Alerte niveau=Niveau::Succes titre="Punition(s) donnée(s)".to_string()>
                <ul>{l.into_iter().map(|(t, _)| view! { <li>{t}</li> }).collect_view()}</ul>
                <p>"Les familles sont prévenues selon la nature de la punition."</p>
            </Alerte>
        })}
        {incident.map(|_| view! {
            <Alerte niveau=Niveau::Info titre="Cette punition sera rattachée à l'incident ouvert".to_string()/>
        })}
        <section class="classe-section" aria-labelledby="pun-quoi">
            <h2 id="pun-quoi">"Quelle punition ?"</h2>
            <Selection id="pun-type".to_string() libelle="Punition".to_string() valeur=type_id options=options requis=true/>
            <ZoneTexte id="pun-travail".to_string() libelle="Travail à faire (facultatif)".to_string() valeur=travail
                aide="Précis et réalisable. Jamais de lignes à copier ni de zéro : le serveur refuse ces natures.".to_string()/>
            <div class="dis-ligne">
                <ChampTexte id="pun-echeance".to_string() libelle="À rendre pour le (facultatif)".to_string() valeur=echeance genre="date"/>
                <ChampTexte id="pun-duree".to_string() libelle="Durée en minutes (retenue)".to_string() valeur=duree inputmode="numeric".to_string()/>
            </div>
            <ZoneTexte id="pun-interne".to_string() libelle="Pour la vie scolaire seulement (facultatif)".to_string() valeur=motif_interne
                aide="Jamais montré aux familles.".to_string()/>
        </section>
        <section class="classe-section" aria-labelledby="pun-qui">
            <h2 id="pun-qui">"Pour qui ?"</h2>
            <ul class="dis-personnes" aria-label="Élèves punis">
                <For each=move || eleves.get() key=|e| e.cle let:e>
                    <LigneEleve e=e eleves=eleves/>
                </For>
            </ul>
            {move || eleves.with(Vec::is_empty).then(|| view! { <p class="texte-attenue">"Aucun élève choisi."</p> })}
            {move || erreur_liste.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <RechercheEleve id="pun-eleve".to_string() libelle="Chercher un élève (nom ou prénom)".to_string()
                action="Punir l'élève".to_string()
                on_choisir=Callback::new(move |(id, nom): (Uuid, String)| {
                    let n = cle.get_untracked() + 1;
                    let mut l = eleves.get_untracked();
                    match ajouter_eleve(&mut l, n, id, &nom) {
                        Ok(()) => { cle.set(n); eleves.set(l); erreur_liste.set(None); }
                        Err(m) => erreur_liste.set(Some(m.to_string())),
                    }
                })/>
            <p class="texte-attenue">{format!("{ELEVES_MAX} élèves au plus à la fois.")}</p>
        </section>
        <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
            on_click=Callback::new(envoyer)>"Donner la punition"</Bouton>
    }
    .into_any()
}

#[component]
fn LigneEleve(e: EleveSaisi, eleves: RwSignal<Vec<EleveSaisi>>) -> impl IntoView {
    let cle = e.cle;
    let motif = RwSignal::new(String::new());
    Effect::new(move |_| {
        let v = motif.get();
        eleves.update(|l| {
            if let Some(x) = l.iter_mut().find(|x| x.cle == cle) {
                if x.motif_famille != v {
                    x.motif_famille = v;
                }
            }
        });
    });
    let retrait = format!("Retirer {} de la liste", e.nom);
    view! {
        <li class="dis-personne">
            <p><strong>{e.nom.clone()}</strong></p>
            <ZoneTexte id=format!("pun-motif-{cle}")
                libelle=format!("Motif que la famille de {} lira", e.nom) valeur=motif requis=true
                aide=format!("Obligatoire, propre à cet élève ({MOTIF_FAMILLE_MAX} caractères au plus). Ne nommez aucun autre élève.")/>
            <Bouton variante=Variante::Discret libelle_accessible=retrait
                on_click=Callback::new(move |_| eleves.update(|l| l.retain(|x| x.cle != cle)))>"Retirer"</Bouton>
        </li>
    }
}

// ═══════════════════════════════════ Mes punitions ═══════════════════════════════════

#[component]
pub fn PageMesPunitions() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let punitions = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_mes_punitions().await }
    });
    view! {
        <Title text="Mes punitions"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Mes punitions".to_string()
            sous_titre="Les punitions que vous avez données, et où elles en sont.".to_string()
        >
            <LienBouton href="/web/discipline/punitions/donner" variante=Variante::Primaire>"Donner une punition"</LienBouton>
        </EnTetePage>
        {move || match punitions.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos punitions…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| punitions.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune punition" message="Vous n'avez donné aucune punition."/>
            }.into_any(),
            Some(Ok(l)) => view! { <TableMesPunitions lignes=l version=version/> }.into_any(),
        }}
    }
}

#[component]
fn TableMesPunitions(lignes: Vec<PunitionDto>, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <table class="ui-tableau dis-tableau">
            <caption class="ui-sr">"Mes punitions : numéro, élève, punition, état"</caption>
            <thead>
                <tr>
                    <th scope="col">"Punition"</th>
                    <th scope="col">"Élève"</th>
                    <th scope="col">"Nature"</th>
                    <th scope="col">"État"</th>
                    <th scope="col">"Actions"</th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|p| {
                    let id = p.id;
                    let possible = actions_possibles(&p);
                    let retenue = est_retenue(&p.nature);
                    let prevue = p.seance_debut.map(|d| format!(" — {}", date_heure_paris(d))).unwrap_or_default();
                    let etiquette = format!("Marquer {} comme faite", p.numero);
                    view! {
                        <tr>
                            <th scope="row">{p.numero.clone()}</th>
                            <td>{p.eleve_nom.clone()}</td>
                            <td>{p.type_libelle.clone()}{(!prevue.is_empty()).then_some(prevue)}</td>
                            <td><Badge libelle=libelle_etat_punition(&p.etat).to_string() ton=ton(&p.etat)/></td>
                            <td>
                                {(possible && !retenue).then(|| view! {
                                    <Bouton variante=Variante::Secondaire libelle_accessible=etiquette
                                        en_cours=Signal::derive(move || ecriture.en_cours.get())
                                        on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().discipline_punition_effectuee(id).await
                                                    .map(|_| "Punition marquée faite.".to_string())
                                            });
                                        })>"Faite"</Bouton>
                                })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════════════ À suivre (vie scolaire) ═══════════════════════════════════

#[component]
pub fn PageASuivre() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let a_suivre = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_punitions_a_suivre().await }
    });
    let seances = LocalResource::new(move || {
        let _ = version.get();
        let (du, au) = fenetre_planning(aujourdhui());
        async move { session::client().discipline_planning_retenues(du, au).await }
    });
    view! {
        <Title text="Punitions à suivre"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Punitions à suivre".to_string()
            sous_titre="Retenues manquées ou jamais planifiées : à replacer sur une séance, ou à lever avec un motif.".to_string()
        >
            <LienBouton href="/web/discipline/retenues" variante=Variante::Secondaire>"Séances de retenue"</LienBouton>
        </EnTetePage>
        {move || match a_suivre.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des punitions à suivre…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_suivre.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Rien à suivre" message="Aucune retenue manquée ni à planifier."/>
            }.into_any(),
            Some(Ok(l)) => {
                let proposables = match seances.get() {
                    Some(Ok(s)) => seances_proposables(&s),
                    _ => Vec::new(),
                };
                view! { <ListeASuivre lignes=l seances=proposables version=version/> }.into_any()
            }
        }}
    }
}

#[component]
fn ListeASuivre(
    lignes: Vec<PunitionASuivreDto>,
    seances: Vec<SeanceRetenueDto>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let seances = StoredValue::new(seances);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ul class="dis-personnes">
            {lignes.into_iter().map(|p| view! { <LigneASuivre p=p seances=seances ecriture=ecriture/> }).collect_view()}
        </ul>
    }
}

#[component]
fn LigneASuivre(
    p: PunitionASuivreDto,
    seances: StoredValue<Vec<SeanceRetenueDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = p.punition_id;
    let seance = RwSignal::new(String::new());
    let preavis = RwSignal::new(false);
    let ouvert = RwSignal::new(false);
    let lever = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir une séance…".to_string()))
            .chain(seances.with_value(|l| {
                l.iter()
                    .map(|s| {
                        (
                            s.id.to_string(),
                            format!("{} — {}", libelle_seance(s), places(s)),
                        )
                    })
                    .collect::<Vec<_>>()
            }))
            .collect();
    let aucune_seance = options.len() == 1;
    let jours = jours_depuis(p.donnee_le, chrono::Utc::now());
    let derniere = p
        .derniere_presence
        .as_deref()
        .map(super::modele_d2::libelle_presence);
    let affecter = move |_| match Uuid::parse_str(&seance.get()) {
        Ok(s) => {
            let court = preavis.get();
            ecriture.lancer(async move {
                session::client()
                    .discipline_affecter_retenue(id, s, court)
                    .await
                    .map(|_| "Retenue planifiée.".to_string())
            });
        }
        Err(_) => ecriture.erreur.set(Some("Choisissez la séance.".into())),
    };
    let confirmer = move |_| match motif_recevable(&motif.get()) {
        Ok(m) => {
            let l = lever.get();
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_annuler_ou_lever_punition(id, l, &m)
                    .await
                    .map(|_| {
                        if l {
                            "Punition levée."
                        } else {
                            "Punition annulée."
                        }
                        .to_string()
                    })
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let titre_dialogue = format!("Motif pour {}", p.numero);
    let dialogue_id = format!("pun-dialogue-{id}");
    view! {
        <li class="dis-personne">
            <p>
                <strong>{p.numero.clone()}</strong>" — "{p.eleve_nom.clone()}" "
                <Badge libelle=libelle_etat_punition(&p.etat).to_string() ton=ton(&p.etat)/>
            </p>
            <p class="texte-attenue">
                {format!("{} · donnée il y a {} jour(s)", libelle_nature(&p.nature), jours)}
                {derniere.map(|d| format!(" · dernière présence : {d}"))}
            </p>
            {if aucune_seance {
                view! { <p class="texte-attenue">"Aucune séance de retenue ouverte dans les deux semaines à venir."</p> }.into_any()
            } else {
                view! {
                    <Selection id=format!("pun-seance-{id}") libelle=format!("Séance pour {}", p.numero) valeur=seance options=options/>
                    <Case id=format!("pun-preavis-{id}") libelle="J'accepte un préavis de moins de deux jours ouvrés (tracé)".to_string() coche=preavis/>
                    <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(affecter)>"Planifier la retenue"</Bouton>
                }.into_any()
            }}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { lever.set(true); ouvert.set(true); })>"Lever"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| { lever.set(false); ouvert.set(true); })>"Annuler"</Bouton>
            </div>
            <Dialogue ouvert=ouvert titre=titre_dialogue id=dialogue_id>
                <p>"Le motif est conservé et lu par la famille."</p>
                <ZoneTexte id=format!("pun-motif-annul-{id}") libelle="Motif".to_string() valeur=motif requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Confirmer"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}
