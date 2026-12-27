//! Calculs de paie du mois (socle 49, lot RH12b) : `/web/paie/calculs`. Lancer le calcul d'un employeur, consulter les
//! bulletins calculés, valider (par un autre compte que celui qui a lancé : les bulletins sont alors déposés au coffre des
//! salariés), annuler un calcul non validé. Le serveur reste l'autorité (droits, séparation des rôles, un calcul par mois).

pub mod modele;

use chrono::Datelike;
use ent_types::paie_rh16::CalculPaieResumeDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    euros, libelle_etat, motif_valide, periode, peut_annuler, peut_valider, phrase_autre_compte,
    phrase_depot, phrase_journal, phrase_lancement, phrase_totaux, titre_validation, ton_etat,
};

#[component]
pub fn PageCalculsPaie() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Calculs de paie"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Calculs de paie".to_string()
            sous_titre="Lancer le calcul du mois, le contrôler, puis le faire valider par un autre compte.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_voir_montants_paie() {
            view! { <Calculs/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui calcule ou contrôle la paie."/> }.into_any()
        }}
    }
}

/// Le geste en attente de confirmation sur un calcul.
#[derive(Clone, PartialEq)]
enum Geste {
    /// Le calcul et le titre qui le nomme (mois, employeur).
    Valider(Uuid, String),
    Annuler(Uuid),
}

#[component]
fn Calculs() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_calculs().await }
    });
    let ouvert = RwSignal::new(None::<Uuid>);
    let detail = LocalResource::new(move || {
        let id = ouvert.get();
        let _ = version.get();
        async move {
            match id {
                Some(id) => Some(session::client().paie_calcul(id).await),
                None => None,
            }
        }
    });
    let geste = RwSignal::new(None::<Geste>);
    let motif = RwSignal::new(String::new());
    let employeur = RwSignal::new(String::new());
    let annee = RwSignal::new(aujourdhui().year().to_string());
    let mois = RwSignal::new(aujourdhui().month().to_string());

    let lancer = Callback::new(move |_| {
        let (e, a, m) = (
            employeur.get_untracked(),
            annee.get_untracked(),
            mois.get_untracked(),
        );
        ecriture.lancer(async move {
            let e: Uuid = e
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un employeur.".into()))?;
            let a: i32 = a
                .trim()
                .parse()
                .map_err(|_| ApiError::Invalide("Année invalide.".into()))?;
            let m: u32 = m
                .parse()
                .map_err(|_| ApiError::Invalide("Mois invalide.".into()))?;
            let c = session::client().paie_calculer(e, a, m).await?;
            Ok(phrase_lancement(&c))
        });
    });
    let confirmer = Callback::new(move |_| match geste.get_untracked() {
        Some(Geste::Valider(id, _)) => {
            geste.set(None);
            ecriture.lancer(async move {
                let r = session::client().paie_valider(id).await?;
                Ok(match (r.depot, r.depot_erreur) {
                    (Some(d), _) => format!("Calcul validé. {}", phrase_depot(&d)),
                    (None, Some(e)) => format!("Calcul validé. {e}"),
                    (None, None) => "Calcul validé.".to_string(),
                })
            });
        }
        Some(Geste::Annuler(id)) => {
            let m = motif.get_untracked();
            if !motif_valide(&m) {
                ecriture
                    .erreur
                    .set(Some("Indiquez un motif de 5 à 300 caractères.".into()));
                return;
            }
            geste.set(None);
            motif.set(String::new());
            ecriture.lancer(async move {
                session::client().paie_annuler(id, m.trim()).await?;
                Ok("Calcul annulé.".to_string())
            });
        }
        None => {}
    });
    // Ce qui manque pour le mois choisi : dossiers nommés, valeurs du référentiel, blocages des variables arrêtées.
    let controle = RwSignal::new(None::<(Uuid, i32, u32)>);
    let manques = LocalResource::new(move || {
        let demande = controle.get();
        let _ = version.get();
        async move {
            match demande {
                Some((e, a, m)) => Some(verifier_mois(e, a, m).await),
                None => None,
            }
        }
    });
    let verifier = Callback::new(move |_| {
        if let (Ok(e), Ok(a), Ok(m)) = (
            employeur.get_untracked().parse::<Uuid>(),
            annee.get_untracked().trim().parse::<i32>(),
            mois.get_untracked().parse::<u32>(),
        ) {
            controle.set(Some((e, a, m)));
        } else {
            ecriture.erreur.set(Some(
                "Choisissez un employeur, un mois et une année.".into(),
            ));
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().peut_calculer_paie().then(|| view! {
            <section class="rhe-preuve" aria-label="Lancer un calcul">
                {move || match liste.get() {
                    Some(Ok(l)) => {
                        let options: Vec<(String, String)> = l.employeurs.iter().map(|e| (e.id.to_string(), e.raison_sociale.clone())).collect();
                        if employeur.get_untracked().is_empty() {
                            if let Some((id, _)) = options.first() { employeur.set(id.clone()); }
                        }
                        let mois_opts: Vec<(String, String)> = (1..=12).map(|m| (m.to_string(), modele::libelle_mois(m).to_string())).collect();
                        view! {
                            <Selection id="pc-employeur" libelle="Employeur" valeur=employeur options=options requis=true/>
                            <Selection id="pc-mois" libelle="Mois" valeur=mois options=mois_opts requis=true/>
                            <ChampTexte id="pc-annee" libelle="Année" valeur=annee requis=true/>
                            <div class="rhe-actions">
                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=lancer>"Calculer la paie"</Bouton>
                                <Bouton variante=Variante::Secondaire on_click=verifier>"Vérifier les dossiers"</Bouton>
                            </div>
                        }.into_any()
                    }
                    // L'erreur est montrée par la liste des calculs, plus bas.
                    Some(Err(_)) => ().into_any(),
                    None => view! { <Squelette lignes=2 libelle="Chargement des employeurs…"/> }.into_any(),
                }}
            </section>
        })}
        {move || controle.get().map(|_| view! {
            <section class="rhe-preuve" aria-label="Dossiers à compléter" aria-live="polite">
                <strong>"Vérification du mois"</strong>
                {move || match manques.get() {
                    None | Some(None) => view! { <Squelette lignes=2 libelle="Vérification des dossiers…"/> }.into_any(),
                    Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| manques.refetch())/> }.into_any(),
                    Some(Some(Ok(l))) if l.is_empty() => view! { <p>"Rien ne manque dans les dossiers : le calcul peut être lancé."</p> }.into_any(),
                    Some(Some(Ok(l))) => view! {
                        <p>"Aucun bulletin n'est calculé tant que ces points ne sont pas réglés (un seul calcul par mois et par employeur). Les dossiers se complètent dans « Salariés et contrats »."</p>
                        <ul class="rhe-liste">
                            {l.into_iter().map(|x| view! { <li class="rhe-ligne">{x}</li> }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </section>
        })}
        {move || geste.get().map(|g| {
            let (titre, texte) = match &g {
                Geste::Valider(_, titre) => (titre.clone(), "La validation est définitive : les bulletins sont figés, les cumuls de l'année mis à jour et les bulletins déposés dans le coffre des salariés."),
                Geste::Annuler(_) => ("Annuler ce calcul ?".to_string(), "Un calcul annulé peut être relancé pour le même mois. Indiquez le motif (5 à 300 caractères)."),
            };
            let annule = matches!(g, Geste::Annuler(_));
            let nom_section = titre.clone();
            view! {
                <section class="rhe-preuve" aria-label=nom_section>
                    <strong>{titre}</strong>
                    <p>{texte}</p>
                    {annule.then(|| view! { <ChampTexte id="pc-motif" libelle="Motif" valeur=motif requis=true/> })}
                    <div class="rhe-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=confirmer>"Confirmer"</Bouton>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Renoncer"</Bouton>
                    </div>
                </section>
            }
        })}
        <section class="rhe-section" aria-labelledby="pc-liste">
            <h2 id="pc-liste" class="vs-section-titre">"Calculs"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des calculs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.calculs.is_empty() => view! { <EtatVide titre="Aucun calcul" message="Lancez le calcul du mois pour un employeur."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.calculs.into_iter().map(|c| ligne(c, moteur, ouvert, geste, ecriture)).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || ouvert.get().map(|_| view! {
            <section class="rhe-section" aria-labelledby="pc-detail">
                <h2 id="pc-detail" class="vs-section-titre">"Bulletins du calcul"</h2>
                {move || match detail.get() {
                    None | Some(None) => view! { <Squelette lignes=3 libelle="Chargement des bulletins…"/> }.into_any(),
                    Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                    Some(Some(Ok(d))) => view! {
                        {(!d.sans_bulletin.is_empty()).then(|| view! {
                            <div role="alert">
                                <p><strong>"Sans bulletin dans ce calcul"</strong></p>
                                <ul class="rhe-liste">
                                    {d.sans_bulletin.iter().map(|s| view! { <li class="rhe-ligne">{s.clone()}</li> }).collect_view()}
                                </ul>
                            </div>
                        })}
                        <ul class="rhe-liste">
                            {d.bulletins.into_iter().map(|b| {
                                let bloquantes = b.anomalies.iter().filter(|a| a.gravite == "bloquante").count();
                                let avert = b.anomalies.len() - bloquantes;
                                view! {
                                    <li class="rhe-ligne">
                                        <strong>{b.salarie_nom.clone().map(|n| format!("{n} · ")).unwrap_or_default()}{b.numero.clone()}</strong>
                                        <span>{if moteur.get_untracked().peut_calculer_paie() {
                                            format!("Brut {} · net à payer {}", euros(b.brut_centimes), euros(b.net_a_payer_centimes))
                                        } else {
                                            format!("Brut {}", euros(b.brut_centimes))
                                        }}</span>
                                        {(bloquantes > 0).then(|| view! { <Badge libelle=format!("{bloquantes} anomalie(s) bloquante(s)") ton=ent_web_ui::TonEtat::Mal/> })}
                                        {(avert > 0).then(|| view! { <Badge libelle=format!("{avert} avertissement(s)") ton=ent_web_ui::TonEtat::Avertissement/> })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </section>
        })}
    }
}

/// Dossiers incomplets (nommés), valeurs absentes du référentiel et blocages de la période du mois.
async fn verifier_mois(employeur: Uuid, annee: i32, mois: u32) -> Result<Vec<String>, ApiError> {
    let client = session::client();
    let p = client.paie_precontrole(employeur, annee, mois).await?;
    let mut l = p.manques;
    l.extend(p.parametres_absents.into_iter().map(|x| {
        if x.cle.is_empty() {
            format!("valeur absente du référentiel : {}", x.code)
        } else {
            format!("valeur absente du référentiel : {} ({})", x.code, x.cle)
        }
    }));
    let periode = client.paie_periodes().await.ok().and_then(|ps| {
        ps.into_iter().find(|x| {
            x.employeur_id == employeur && x.mois.year() == annee && x.mois.month() == mois
        })
    });
    match periode {
        None => {
            l.push("aucune période de variables pour ce mois : l'ouvrir puis l'arrêter".to_string())
        }
        Some(x) if x.etat == "arretee" => {
            l.extend(client.paie_apercu_periode(x.id).await?.blocages)
        }
        Some(_) => l.push("la période du mois n'est pas arrêtée".to_string()),
    }
    l.sort();
    l.dedup();
    Ok(l)
}

fn ligne(
    c: CalculPaieResumeDto,
    moteur: Signal<crate::noyau::droits_moteur::DroitsMoteur>,
    ouvert: RwSignal<Option<Uuid>>,
    geste: RwSignal<Option<Geste>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = c.id;
    let m = moteur.get_untracked();
    let valide = peut_valider(&c, m.peut_valider_paie());
    let annule = peut_annuler(&c, m.peut_calculer_paie());
    let autre = phrase_autre_compte(&c, m.peut_valider_paie());
    let redeposer = c.etat == "valide" && m.peut_valider_paie();
    let lire = m.peut_voir_montants_paie();
    let titre = titre_validation(&c);
    view! {
        <li class="rhe-ligne">
            <strong>{format!("{} — {}", periode(c.annee, c.mois), c.employeur)}</strong>
            <Badge libelle=libelle_etat(&c.etat) ton=ton_etat(&c.etat)/>
            <span>{phrase_totaux(&c, m.peut_calculer_paie())}</span>
            {autre.map(|p| view! { <span class="texte-attenue">{p}</span> })}
            {lire.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Voir les bulletins"</Bouton>
            })}
            {valide.then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                    // Les bulletins s'ouvrent avec la confirmation : on y lit aussi qui n'en a pas.
                    if lire {
                        ouvert.set(Some(id));
                    }
                    geste.set(Some(Geste::Valider(id, titre.clone())));
                })>"Valider"</Bouton>
            })}
            {annule.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(Some(Geste::Annuler(id))))>"Annuler le calcul"</Bouton>
            })}
            {redeposer.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let d = session::client().paie_deposer_bulletins(id).await?;
                        Ok(phrase_depot(&d))
                    });
                })>"Redéposer les bulletins"</Bouton>
            })}
            {redeposer.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let e = session::client().paie_transmettre_journal(id).await?;
                        Ok(phrase_journal(&e))
                    });
                })>"Transmettre le journal à la comptabilité"</Bouton>
            })}
        </li>
    }
}
