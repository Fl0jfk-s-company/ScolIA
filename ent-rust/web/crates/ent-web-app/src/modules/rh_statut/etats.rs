//! `/web/rh/etats` (RH24) : payeurs externes, états mensuels, lignes, contrôle, arrêté, remise, accusé, rectificatif,
//! contestations des agents, export CSV.

use std::collections::HashMap;

use ent_types::paie_rh::*;
use ent_types::paie_rh_listes::EngagementNommeDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::*;
use super::{date_saisie, exporter, nom_de, noms_engagements, options_engagements, refuser, Page};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageEtatsPayeurs() -> impl IntoView {
    view! {
        <Page titre="Payeurs et états mensuels" sous_titre="Les états remis au rectorat, au mutualisateur ou à la collectivité." actions={&["rh.payeur.parametrer", "rh.etats.exporter", "rh.etat.arreter"]}>
            <Contenu/>
        </Page>
    }
}

#[derive(Clone, Copy)]
struct Droits {
    parametrer: Memo<bool>,
    exporter: Memo<bool>,
    arreter: Memo<bool>,
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let droits = Droits {
        parametrer: Memo::new(move |_| moteur.get().a("rh.payeur.parametrer")),
        exporter: Memo::new(move |_| moteur.get().a("rh.etats.exporter")),
        arreter: Memo::new(move |_| moteur.get().a("rh.etat.arreter")),
    };
    let lire = Memo::new(move |_| droits.exporter.get() || droits.arreter.get());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let mois = RwSignal::new(aujourdhui().format("%Y-%m").to_string());
    let ouvert = RwSignal::new(None::<Uuid>);
    // Hors du détail : le rechargement après le contrôle ne doit pas effacer les anomalies.
    let anomalies = RwSignal::new(None::<(Uuid, Vec<String>)>);
    let payeurs = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rhs_payeurs().await }
    });
    let engagements = LocalResource::new(|| async { session::client().rhs_engagements().await });
    let etats = LocalResource::new(move || {
        let _ = version.get();
        let (m, l) = (mois.get(), lire.get());
        async move {
            match lire_mois(&m) {
                Some(m) if l => Some(session::client().rhs_etats_du_mois(m).await),
                _ => None,
            }
        }
    });
    let retards = LocalResource::new(move || {
        let _ = version.get();
        let l = lire.get();
        async move {
            if l {
                session::client().rhs_etats_en_retard().await.ok()
            } else {
                None
            }
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || retards.get().flatten().filter(|r| !r.is_empty()).map(|r| view! {
            <Alerte niveau=Niveau::Erreur titre={format!("{} état(s) en retard, tous mois confondus.", r.len())}/>
        })}
        <section class="rhe-section" aria-labelledby="et-payeurs">
            <h2 id="et-payeurs" class="vs-section-titre">"Payeurs"</h2>
            <ChampTexte id="et-mois" libelle="Mois des états" genre="month" valeur=mois/>
            {move || match payeurs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des payeurs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| payeurs.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun payeur" message="Déclarez d'abord un payeur externe."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{p.libelle}</strong>
                                    <span>{format!("{} · {} · le {} du mois suivant", libelle(&NATURES_PAYEUR, &p.nature), libelle(&FORMATS_PAYEUR, &p.format), p.jour_limite)}</span>
                                    {move || droits.exporter.get().then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            let Some(m) = lire_mois(&mois.get_untracked()) else {
                                                return refuser(ecriture, "Indiquez le mois.");
                                            };
                                            ecriture.lancer(async move {
                                                session::client().rhs_preparer_etat(id, m).await?;
                                                Ok("État préparé.".to_string())
                                            });
                                        })>"Préparer l'état du mois"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <NouveauPayeur ecriture=ecriture droits=droits/>
        </section>
        <section class="rhe-section" aria-labelledby="et-etats">
            <h2 id="et-etats" class="vs-section-titre">"États du mois"</h2>
            {move || {
                let noms_payeurs: HashMap<Uuid, String> = payeurs.get().and_then(Result::ok)
                    .map(|l| l.into_iter().map(|p| (p.id, p.libelle)).collect())
                    .unwrap_or_default();
                match etats.get().flatten() {
                    None => ().into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etats.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun état pour ce mois"/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="rhe-liste">
                            {l.iter().map(|e| {
                                let id = e.id;
                                let nom = noms_payeurs.get(&e.payeur_id).cloned().unwrap_or_else(|| "Payeur".to_string());
                                let titre = if e.rang > 1 { format!("{nom} (rectificatif {})", e.rang - 1) } else { nom };
                                let en_retard = e.en_retard;
                                view! {
                                    <li class="rhe-ligne">
                                        <strong>{titre}</strong>
                                        <Badge libelle=libelle_etat(&e.etat) ton=TonEtat::Info/>
                                        {en_retard.then(|| view! { <Badge libelle="En retard" ton=TonEtat::Mal/> })}
                                        <span>{format!("{} ligne(s)", e.lignes.len())}</span>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Ouvrir"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }
            }}
        </section>
        {move || {
            let etat = etats.get().flatten().and_then(Result::ok)
                .and_then(|l| l.into_iter().find(|e| Some(e.id) == ouvert.get()));
            let eng = engagements.get().and_then(Result::ok).unwrap_or_default();
            etat.map(|e| view! { <Detail e=e eng=eng droits=droits ecriture=ecriture version=version anomalies=anomalies/> })
        }}
    }
}

#[component]
fn NouveauPayeur(ecriture: Ecriture, droits: Droits) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let nature = RwSignal::new("etat_rectorat".to_string());
    let format_remise = RwSignal::new("fichier".to_string());
    let jour = RwSignal::new("5".to_string());
    let envoyer = move || {
        let n = nom.get_untracked().trim().to_string();
        let Some(j) = jour
            .get_untracked()
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|j| (1..=28).contains(j))
        else {
            return refuser(ecriture, "Le jour limite va de 1 à 28.");
        };
        if n.is_empty() {
            return refuser(ecriture, "Indiquez le nom du payeur.");
        }
        let (na, f) = (nature.get_untracked(), format_remise.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .rhs_declarer_payeur(&n, &na, &f, j)
                .await?;
            nom.set(String::new());
            Ok("Payeur déclaré.".to_string())
        });
    };
    view! {
        {move || droits.parametrer.get().then(|| view! {
            <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                <h3>"Déclarer un payeur"</h3>
                <div class="rhe-grille">
                    <ChampTexte id="pa-nom" libelle="Nom" valeur=nom/>
                    <Selection id="pa-nature" libelle="Nature" valeur=nature options={options(&NATURES_PAYEUR)}/>
                    <Selection id="pa-format" libelle="Forme de remise" valeur=format_remise options={options(&FORMATS_PAYEUR)}/>
                    <ChampTexte id="pa-jour" libelle="Jour limite du mois suivant" genre="number" valeur=jour/>
                </div>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Déclarer"</Bouton>
            </form>
        })}
    }
}

fn detail_ligne(l: &EtatPayeurLigneDto) -> String {
    l.heures_centiemes
        .map(heures)
        .or_else(|| l.quantite.map(|q| format!("quantité {q}")))
        .unwrap_or_default()
}

/// Geste irréversible ou d'avancement, confirmé avant envoi.
#[derive(Clone, Copy, PartialEq)]
enum Geste {
    Arreter,
    Remettre,
    Rectifier,
}

#[component]
fn Detail(
    e: EtatPayeurDto,
    eng: Vec<EngagementNommeDto>,
    droits: Droits,
    ecriture: Ecriture,
    version: RwSignal<u32>,
    anomalies: RwSignal<Option<(Uuid, Vec<String>)>>,
) -> impl IntoView {
    let id = e.id;
    let etat = e.etat.clone();
    let ouvert_saisie = modifiable(&etat);
    let noms = noms_engagements(&eng);
    let export: Vec<Vec<String>> = e
        .lignes
        .iter()
        .map(|l| {
            vec![
                nom_de(&noms, l.engagement_id),
                libelle(&NATURES_LIGNE, &l.nature_code),
                date(l.du),
                date(l.au),
                detail_ligne(l),
            ]
        })
        .collect();
    let contenu = csv(
        &["Agent", "Nature", "Du", "Au", "Heures ou quantité"],
        &export,
    );
    let nom_fichier = format!("etat-{}-{}.csv", e.mois.format("%Y-%m"), e.rang);
    let lignes = e
        .lignes
        .iter()
        .map(|l| {
            let ligne = l.id;
            view! {
                <li class="rhe-ligne">
                    <strong>{nom_de(&noms, l.engagement_id)}</strong>
                    <span>{libelle(&NATURES_LIGNE, &l.nature_code)}</span>
                    <span>{periode(l.du, Some(l.au))}</span>
                    <span>{detail_ligne(l)}</span>
                    {move || (ouvert_saisie && droits.exporter.get()).then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().rhs_retirer_ligne(ligne).await?;
                                Ok("Ligne retirée.".to_string())
                            });
                        })>"Retirer"</Bouton>
                    })}
                </li>
            }
        })
        .collect_view();

    // Saisie d'une ligne.
    let engagement = RwSignal::new(String::new());
    let nature = RwSignal::new("service_fait".to_string());
    let du = RwSignal::new(e.mois.to_string());
    let au = RwSignal::new(e.mois.to_string());
    let nb_heures = RwSignal::new(String::new());
    let quantite = RwSignal::new(String::new());
    let envoyer = move || {
        let Ok(en) = engagement.get_untracked().parse::<Uuid>() else {
            return refuser(ecriture, "Choisissez l'engagement.");
        };
        let (Some(d), Some(a)) = (date_saisie(du), date_saisie(au)) else {
            return refuser(ecriture, "Indiquez les deux dates.");
        };
        let h = nb_heures.get_untracked();
        let q = quantite.get_untracked();
        let h_lue = lire_centiemes(&h);
        let q_lue = q.trim().parse::<i64>().ok().filter(|q| *q >= 0);
        if (!h.trim().is_empty() && h_lue.is_none()) || (!q.trim().is_empty() && q_lue.is_none()) {
            return refuser(ecriture, "Heures (ex. 12,5) ou quantité invalide.");
        }
        let n = nature.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .rhs_saisir_ligne(id, en, &n, d, a, h_lue, q_lue)
                .await?;
            Ok("Ligne ajoutée.".to_string())
        });
    };
    let choix_engagements = StoredValue::new(options_engagements(&eng));

    // Contrôle.
    let noms_controle = StoredValue::new(noms.clone());
    let controler = move || {
        ecriture.lancer(async move {
            let r = session::client().rhs_controler_etat(id).await?;
            let l: Vec<String> = r
                .into_iter()
                .map(|a| {
                    let qui = a
                        .engagement_id
                        .map(|i| format!(" : {}", noms_controle.with_value(|n| nom_de(n, i))))
                        .unwrap_or_default();
                    format!("{}{qui}", libelle(&ANOMALIES_ETAT, &a.code))
                })
                .collect();
            let message = if l.is_empty() {
                "État contrôlé sans anomalie."
            } else {
                "Contrôle : anomalies à corriger."
            };
            anomalies.set(Some((id, l)));
            Ok(message.to_string())
        });
    };

    // Gestes confirmés et accusé.
    let geste = RwSignal::new(Geste::Arreter);
    let confirmer = RwSignal::new(false);
    let demander = move |g: Geste| {
        geste.set(g);
        confirmer.set(true);
    };
    let reference = RwSignal::new(String::new());

    let contestations = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rhs_contestations(id).await }
    });
    let reponse = RwSignal::new(String::new());
    let est = StoredValue::new(etat.clone());
    let empreinte = e.empreinte.clone();

    view! {
        <section class="rhe-section" aria-labelledby="et-detail">
            <h2 id="et-detail" class="vs-section-titre">{format!("État de {} : {}", e.mois.format("%m/%Y"), libelle_etat(&etat).to_lowercase())}</h2>
            {empreinte.map(|h| view! { <p class="texte-attenue">{format!("Empreinte : {h}")}</p> })}
            <ul class="rhe-liste">{lignes}</ul>
            <div class="rhe-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter(ecriture, &nom_fichier, &contenu))>"Exporter (CSV)"</Bouton>
                {move || (ouvert_saisie && droits.exporter.get()).then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| controler())>"Contrôler"</Bouton>
                })}
                {move || (est.with_value(|s| s == "controle") && droits.arreter.get()).then(|| view! {
                    <Bouton on_click=Callback::new(move |_| demander(Geste::Arreter))>"Arrêter et signer"</Bouton>
                })}
                {move || (est.with_value(|s| s == "arrete") && droits.exporter.get()).then(|| view! {
                    <Bouton on_click=Callback::new(move |_| demander(Geste::Remettre))>"Noter la remise"</Bouton>
                })}
                {move || (est.with_value(|s| !modifiable(s)) && droits.exporter.get()).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demander(Geste::Rectifier))>"Ouvrir un rectificatif"</Bouton>
                })}
            </div>
            {move || anomalies.get().filter(|(e, a)| *e == id && !a.is_empty()).map(|(_, a)| view! {
                <ul class="rhe-liste">{a.into_iter().map(|t| view! { <li class="rhe-ligne">{t}</li> }).collect_view()}</ul>
            })}
            {move || (est.with_value(|s| s == "remis") && droits.exporter.get()).then(|| view! {
                <form class="rhe-formulaire" on:submit=move |ev| {
                    ev.prevent_default();
                    let r = reference.get_untracked().trim().to_string();
                    if r.is_empty() {
                        return refuser(ecriture, "Indiquez la référence de l'accusé.");
                    }
                    ecriture.lancer(async move {
                        session::client().rhs_accuser_etat(id, &r).await?;
                        Ok("Accusé enregistré.".to_string())
                    });
                }>
                    <ChampTexte id="et-accuse" libelle="Référence de l'accusé du payeur" valeur=reference/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer l'accusé"</Bouton>
                </form>
            })}
            {move || (ouvert_saisie && droits.exporter.get()).then(|| view! {
                <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                    <h3>"Ajouter une ligne"</h3>
                    <div class="rhe-grille">
                        <Selection id="li-engagement" libelle="Engagement" valeur=engagement options={choix_engagements.get_value()}/>
                        <Selection id="li-nature" libelle="Nature" valeur=nature options={options(&NATURES_LIGNE)}/>
                        <ChampTexte id="li-du" libelle="Du" genre="date" valeur=du/>
                        <ChampTexte id="li-au" libelle="Au" genre="date" valeur=au/>
                        <ChampTexte id="li-heures" libelle="Heures (ex. 12,5)" valeur=nb_heures/>
                        <ChampTexte id="li-quantite" libelle="Quantité" genre="number" valeur=quantite/>
                    </div>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
                </form>
            })}
            <h3>"Contestations"</h3>
            {move || match contestations.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des contestations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contestations.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune contestation."</p> }.into_any(),
                Some(Ok(l)) => {
                    let a_traiter = l.iter().any(|c| !c.traitee);
                    view! {
                        {move || (a_traiter && droits.exporter.get()).then(|| view! {
                            <ChampTexte id="co-reponse" libelle="Réponse à la contestation" valeur=reponse/>
                        })}
                        <ul class="rhe-liste">
                            {l.into_iter().map(|c| {
                                let cid = c.id;
                                let traitee = c.traitee;
                                view! {
                                    <li class="rhe-ligne">
                                        <strong>{c.objet}</strong>
                                        <span>{c.reponse.unwrap_or_else(|| "Sans réponse".to_string())}</span>
                                        {move || (!traitee && droits.exporter.get()).then(|| view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let r = reponse.get_untracked().trim().to_string();
                                                if r.is_empty() {
                                                    return refuser(ecriture, "Écrivez la réponse.");
                                                }
                                                ecriture.lancer(async move {
                                                    session::client().rhs_traiter_contestation(cid, &r).await?;
                                                    Ok("Contestation traitée.".to_string())
                                                });
                                            })>"Répondre"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <Confirmation
                ouvert=confirmer
                id="et-geste"
                titre="Confirmer"
                message="Arrêter fige l'état ; la remise et le rectificatif sont inscrits à l'historique. ScolIA n'envoie rien au payeur."
                on_confirmer=Callback::new(move |_| {
                    let g = geste.get_untracked();
                    ecriture.lancer(async move {
                        let c = session::client();
                        Ok(match g {
                            Geste::Arreter => { c.rhs_arreter_etat(id).await?; "État arrêté." }
                            Geste::Remettre => { c.rhs_remettre_etat(id).await?; "Remise notée." }
                            Geste::Rectifier => { c.rhs_rectifier_etat(id).await?; "Rectificatif ouvert." }
                        }.to_string())
                    });
                })
            />
        </section>
    }
}
