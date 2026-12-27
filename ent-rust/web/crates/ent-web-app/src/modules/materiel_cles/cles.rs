//! Gestion des clés : organigramme, trousseaux, remises, retours, pertes, réglages.

use ent_types::materiel_cles::{
    CleSaisieDto, PerteSaisieDto, ReglageClesDto, RemiseSaisieDto, SerrureSaisieDto,
    TableauClesDto, TrousseauSaisieDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{ligne_cle, options, resoudre, TYPES_CLE};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub fn Gestion(t: TableauClesDto, ecriture: Ecriture) -> impl IntoView {
    let serrures: Vec<(String, Uuid)> = t.serrures.iter().map(|s| (s.code.clone(), s.id)).collect();
    let cles: Vec<(String, Uuid)> = t.cles.iter().map(|c| (c.etiquette.clone(), c.id)).collect();
    let mut trousseaux = vec![(String::new(), "Aucun (clés ci-dessous)".to_string())];
    trousseaux.extend(t.trousseaux.iter().map(|x| {
        (
            x.id.to_string(),
            format!("{} · {} ({} clés)", x.code, x.libelle, x.cles),
        )
    }));
    let reglage = t.reglage.clone();
    view! {
        <section aria-labelledby="cles-gestion">
            <h2 id="cles-gestion" class="vs-section-titre">"Toutes les clés"</h2>
            {t.cles.is_empty().then(|| view! { <p class="texte-attenue">"Aucune clé enregistrée."</p> })}
            <ul class="voy-liste voy-liste--simple">
                {t.cles.into_iter().map(|c| {
                    let (id, pret, etat, texte) = (c.id, c.pret_id, c.etat.clone(), ligne_cle(&c));
                    view! {
                        <li class="voy-ligne">
                            <span>{texte}</span>
                            {pret.map(|p| view! {
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().materiel_retour(p, None).await?;
                                        Ok("Retour enregistré.".to_string())
                                    })
                                })>"Rendue"</Bouton>
                            })}
                            {(etat != "perdu" && etat != "reforme").then(|| view! {
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cles_perte_declarer(&PerteSaisieDto { cle_id: id, circonstances: None }).await?;
                                        Ok("Perte enregistrée : la suite reste à décider.".to_string())
                                    })
                                })>"Déclarer perdue"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {t.pertes.into_iter().filter(|p| p.decision == "a_decider").map(|p| {
                let id = p.id;
                let choisir = move |d: &'static str, message: &'static str| Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().cles_perte_decider(id, d).await?;
                        Ok(message.to_string())
                    })
                });
                view! {
                    <p>{format!("Clé {} perdue le {} : que fait-on ?", p.etiquette, p.declaree_le.format("%d/%m/%Y"))}</p>
                    <Bouton en_cours=ecriture.en_cours on_click=choisir("changer_serrures", "Demande de changement des serrures ouverte.")>"Changer les serrures"</Bouton>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=choisir("sans_suite", "Classée sans suite.")>"Sans suite"</Bouton>
                }
            }).collect_view()}
        </section>
        <Remettre cles=cles.clone() trousseaux=trousseaux ecriture=ecriture/>
        <Organigramme serrures=serrures cles=cles ecriture=ecriture/>
        <Reglages r=reglage ecriture=ecriture/>
    }
}

#[component]
fn Remettre(
    cles: Vec<(String, Uuid)>,
    trousseaux: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let trousseau = RwSignal::new(String::new());
    let etiquettes = RwSignal::new(String::new());
    let q = RwSignal::new(String::new());
    let retour = RwSignal::new(String::new());
    let externe = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let erreur = RwSignal::new(None::<String>);
    let trouves = LocalResource::new(move || {
        let t = q.get();
        async move {
            if t.trim().chars().count() < 2 {
                Ok(Vec::new())
            } else {
                session::client().materiel_emprunteurs(&t).await
            }
        }
    });
    let cles = StoredValue::new(cles);
    view! {
        <section aria-labelledby="cles-remettre">
            <h2 id="cles-remettre" class="vs-section-titre">"Remettre des clés"</h2>
            <Selection id="cles-trousseau" libelle="Trousseau" valeur=trousseau options=trousseaux/>
            <ChampTexte id="cles-etiquettes" libelle="Ou étiquettes des clés, séparées par des virgules" valeur=etiquettes/>
            <ChampTexte id="cles-agent" libelle="À qui (nom d'un agent, 2 lettres au moins)" valeur=q/>
            {move || choisi.get().map(|(_, n)| view! { <p role="status">{format!("Détenteur choisi : {n}")}</p> })}
            {move || trouves.get().and_then(Result::ok).map(|l| view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().filter(|e| e.genre == "agent").map(|e| {
                        let nom = format!("{} {}", e.prenom.unwrap_or_default(), e.nom);
                        let (id, n) = (e.id, nom.clone());
                        view! {
                            <li class="voy-ligne">
                                <span>{nom}</span>
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisi.set(Some((id, n.clone()))))>"Choisir"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            <ChampTexte id="cles-retour" libelle="Retour prévu le (vide : fin d'année)" valeur=retour genre="date"/>
            <ChampTexte id="cles-externe" libelle="Pour un intervenant extérieur (facultatif)" valeur=externe/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let trousseau_id = Uuid::parse_str(&trousseau.get_untracked()).ok();
                let cle_ids = if trousseau_id.is_some() {
                    Ok(Vec::new())
                } else {
                    cles.with_value(|c| resoudre(&etiquettes.get_untracked(), c))
                };
                match (cle_ids, choisi.get_untracked()) {
                    (Err(m), _) => erreur.set(Some(m)),
                    (Ok(ids), _) if ids.is_empty() && trousseau_id.is_none() => erreur.set(Some("Indiquez un trousseau ou des clés.".into())),
                    (_, None) => erreur.set(Some("Choisissez l'agent.".into())),
                    (Ok(cle_ids), Some((user_id, _))) => {
                        erreur.set(None);
                        let s = RemiseSaisieDto {
                            cle_ids,
                            trousseau_id,
                            user_id,
                            retour_prevu: retour.get_untracked().parse().ok(),
                            detenteur_externe: Some(externe.get_untracked()).filter(|x| !x.trim().is_empty()),
                            signee_papier: false,
                        };
                        ecriture.lancer(async move {
                            session::client().cles_remettre(&s).await?;
                            Ok("Remise enregistrée.".to_string())
                        })
                    }
                }
            })>"Enregistrer la remise"</Bouton>
        </section>
    }
}

#[component]
fn Organigramme(
    serrures: Vec<(String, Uuid)>,
    cles: Vec<(String, Uuid)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (s_code, s_libelle) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let (etiquette, libelle) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let type_cle = RwSignal::new("salle".to_string());
    let ouvre = RwSignal::new(String::new());
    let (t_code, t_libelle, t_cles) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreur = RwSignal::new(None::<String>);
    let serrures = StoredValue::new(serrures);
    let cles = StoredValue::new(cles);
    view! {
        <details>
            <summary>"Organigramme : serrures, clés, trousseaux"</summary>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <h3>"Nouvelle serrure"</h3>
            <ChampTexte id="ser-code" libelle="Code (ex. B12)" valeur=s_code/>
            <ChampTexte id="ser-libelle" libelle="Désignation" valeur=s_libelle/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let s = SerrureSaisieDto { code: s_code.get_untracked(), libelle: s_libelle.get_untracked(), salle_id: None };
                ecriture.lancer(async move {
                    session::client().cles_serrure_creer(&s).await?;
                    Ok("Serrure ajoutée.".to_string())
                })
            })>"Ajouter la serrure"</Bouton>
            <h3>"Clé"</h3>
            <ChampTexte id="cle-etiquette" libelle="Étiquette (unique)" valeur=etiquette/>
            <ChampTexte id="cle-libelle" libelle="Désignation" valeur=libelle/>
            <Selection id="cle-type" libelle="Type" valeur=type_cle options=options(&TYPES_CLE)/>
            <ChampTexte id="cle-ouvre" libelle="Serrures ouvertes (codes séparés par des virgules)" valeur=ouvre/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match serrures.with_value(|c| resoudre(&ouvre.get_untracked(), c)) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(serrure_ids) => {
                        erreur.set(None);
                        let s = CleSaisieDto {
                            etiquette: etiquette.get_untracked(),
                            libelle: libelle.get_untracked(),
                            type_cle: type_cle.get_untracked(),
                            serrure_ids,
                        };
                        ecriture.lancer(async move {
                            session::client().cles_creer(&s).await?;
                            Ok("Clé enregistrée.".to_string())
                        })
                    }
                }
            })>"Enregistrer la clé"</Bouton>
            <h3>"Trousseau"</h3>
            <ChampTexte id="tr-code" libelle="Code du trousseau" valeur=t_code/>
            <ChampTexte id="tr-libelle" libelle="Désignation" valeur=t_libelle/>
            <ChampTexte id="tr-cles" libelle="Clés (étiquettes séparées par des virgules)" valeur=t_cles/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match cles.with_value(|c| resoudre(&t_cles.get_untracked(), c)) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(cle_ids) => {
                        erreur.set(None);
                        let s = TrousseauSaisieDto { code: t_code.get_untracked(), libelle: t_libelle.get_untracked(), cle_ids };
                        ecriture.lancer(async move {
                            session::client().cles_trousseau(&s).await?;
                            Ok("Trousseau enregistré.".to_string())
                        })
                    }
                }
            })>"Enregistrer le trousseau"</Bouton>
        </details>
    }
}

#[component]
fn Reglages(r: ReglageClesDto, ecriture: Ecriture) -> impl IntoView {
    let oui_non = || {
        vec![
            ("oui".to_string(), "Oui".to_string()),
            ("non".to_string(), "Non".to_string()),
        ]
    };
    let signal = |v: bool| RwSignal::new(if v { "oui" } else { "non" }.to_string());
    let passe = signal(r.passe_general_direction);
    let un = signal(r.casiers_un_par_personne);
    let vs = signal(r.casiers_vie_scolaire);
    let mois = RwSignal::new(r.retour_mois.to_string());
    let liste_mois = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ]
    .iter()
    .enumerate()
    .map(|(i, m)| ((i + 1).to_string(), (*m).to_string()))
    .collect::<Vec<_>>();
    view! {
        <details>
            <summary>"Réglages (direction)"</summary>
            <Selection id="reg-passe" libelle="Passe général réservé à la direction" valeur=passe options=oui_non()/>
            <Selection id="reg-un" libelle="Un seul casier par personne" valeur=un options=oui_non()/>
            <Selection id="reg-vs" libelle="La vie scolaire gère aussi les casiers" valeur=vs options=oui_non()/>
            <Selection id="reg-mois" libelle="Retour des clés proposé à la fin de" valeur=mois options=liste_mois/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let s = ReglageClesDto {
                    passe_general_direction: passe.get_untracked() == "oui",
                    casiers_un_par_personne: un.get_untracked() == "oui",
                    casiers_vie_scolaire: vs.get_untracked() == "oui",
                    retour_mois: mois.get_untracked().parse().unwrap_or(8),
                };
                ecriture.lancer(async move {
                    session::client().cles_reglage(&s).await?;
                    Ok("Réglages enregistrés.".to_string())
                })
            })>"Enregistrer les réglages"</Bouton>
        </details>
    }
}
