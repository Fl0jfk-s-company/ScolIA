//! États vers les payeurs externes (socle 49, lot RH24) : `/web/rh/etats-payeurs` (payeurs, états du mois, contrôle, arrêté,
//! remise, accusé, rectificatif, contestations) et `/web/rh/mon-etat-service` (mon état de service du mois, contestation).
//! Les états sont **préparés** par ScolIA et **remis** par une personne : aucun dépôt automatique chez le payeur. Aucune donnée
//! médicale. Le serveur reste l'autorité (droits `rh.etats.exporter`, `rh.etat.arreter`, `rh.payeur.parametrer`).

mod ligne;
pub mod modele;

use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::phrases_rh::{mois_en_lettres, mois_precedent, mois_suivant, premier_du_mois};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use ligne::AjouterLigne;
use modele::{
    intitule_valide, jour_limite, libelle_anomalie, libelle_etat, libelle_format,
    libelle_nature_payeur, objet_valide, peut_accuser, peut_arreter, peut_controler,
    peut_rectifier, peut_remettre, phrase_controle, phrase_ligne, phrase_lignes, phrase_limite,
    titre_etat, ton_etat, FORMATS, NATURES_PAYEUR,
};

#[component]
pub fn PageEtatsPayeurs() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="États vers les payeurs"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="États vers les payeurs externes".to_string()
            sous_titre="Les états de service que ScolIA prépare pour le rectorat, la DSDEN, l'EPLE mutualisateur ou la collectivité : une personne les remet.".to_string()
        />
        {move || if droits.get().personnel && (moteur.get().peut_exporter_etats_rh() || moteur.get().peut_arreter_etats_rh()) {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui prépare les états vers les payeurs."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let mois = RwSignal::new(premier_du_mois(aujourdhui()));
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let payeurs = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_payeurs().await }
    });
    let etats = LocalResource::new(move || {
        let (_, m) = (version.get(), mois.get());
        async move { session::client().rh_etats_du_mois(m).await }
    });
    let en_retard = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_etats_en_retard().await }
    });
    let accuse_ref = RwSignal::new(String::new());
    let reponse = RwSignal::new(String::new());
    let controle = RwSignal::new(None::<(Uuid, Vec<ent_types::paie_rh::ControleEtatDto>)>);
    let contestations = RwSignal::new(None::<(Uuid, Vec<ent_types::paie_rh::ContestationEtatDto>)>);
    // Formulaire de déclaration d'un payeur.
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new(NATURES_PAYEUR[0].0.to_string());
    let format = RwSignal::new(FORMATS[0].0.to_string());
    let jour = RwSignal::new("5".to_string());
    let options_natures: Vec<(String, String)> = NATURES_PAYEUR
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let options_formats: Vec<(String, String)> = FORMATS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let declarer = Callback::new(move |_| {
        let (l, n, f, j) = (
            libelle.get_untracked(),
            nature.get_untracked(),
            format.get_untracked(),
            jour.get_untracked(),
        );
        ecriture.lancer(async move {
            if !intitule_valide(&l) {
                return Err(ent_web_api::ApiError::Invalide(
                    "L'intitulé du payeur est obligatoire (120 caractères au plus).".to_string(),
                ));
            }
            let j = jour_limite(&j).ok_or_else(|| {
                ent_web_api::ApiError::Invalide(
                    "Le jour limite est un jour du mois de 1 à 28.".to_string(),
                )
            })?;
            session::client()
                .rh_declarer_payeur(l.trim(), &n, &f, j)
                .await?;
            libelle.set(String::new());
            Ok("Payeur déclaré.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="ep-payeurs">
            <h2 id="ep-payeurs" class="vs-section-titre">"Payeurs"</h2>
            {move || match payeurs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des payeurs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| payeurs.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun payeur" message="Déclarez le premier payeur externe pour préparer un état."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            let m = mois.get_untracked();
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{p.libelle.clone()}</strong>
                                    <span>{libelle_nature_payeur(&p.nature)}</span>
                                    <span>{libelle_format(&p.format)}</span>
                                    <span class="texte-attenue">{phrase_limite(m, p.jour_limite)}</span>
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let m = mois.get_untracked();
                                        ecriture.lancer(async move {
                                            session::client().rh_preparer_etat(id, m).await?;
                                            Ok(format!("État de {} préparé.", mois_en_lettres(m)))
                                        });
                                    })>"Préparer l'état du mois"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || moteur.get().peut_parametrer_payeurs_rh().then(|| view! {
                <div class="rhe-actions">
                    <ChampTexte id="ep-libelle" libelle="Intitulé du payeur" valeur=libelle requis=true/>
                    <Selection id="ep-nature" libelle="Nature" valeur=nature options=options_natures.clone()/>
                    <Selection id="ep-format" libelle="Format de remise" valeur=format options=options_formats.clone()/>
                    <ChampTexte id="ep-jour" libelle="Jour limite du mois (1 à 28)" valeur=jour genre="number" requis=true/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=declarer>"Déclarer le payeur"</Bouton>
                </div>
            })}
        </section>
        <section class="rhe-section" aria-labelledby="ep-etats">
            <h2 id="ep-etats" class="vs-section-titre">"États du mois"</h2>
            <div class="rhe-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_precedent(*m)))>"Mois précédent"</Bouton>
                <strong>{move || mois_en_lettres(mois.get())}</strong>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_suivant(*m)))>"Mois suivant"</Bouton>
            </div>
            <div class="rhe-actions">
                <ChampTexte id="ep-accuse" libelle="Référence de l'accusé du payeur (pour la remise ou l'accusé)" valeur=accuse_ref/>
                <ChampTexte id="ep-reponse" libelle="Réponse à une contestation (3 à 300 caractères)" valeur=reponse/>
            </div>
            {move || match (etats.get(), payeurs.get()) {
                (None, _) | (_, None) => view! { <Squelette lignes=3 libelle="Chargement des états…"/> }.into_any(),
                (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etats.refetch())/> }.into_any(),
                (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| payeurs.refetch())/> }.into_any(),
                (Some(Ok(l)), _) if l.is_empty() => view! { <EtatVide titre="Aucun état ce mois-ci" message="Préparez l'état d'un payeur ci-dessus."/> }.into_any(),
                (Some(Ok(l)), Some(Ok(ps))) => {
                    let en_retard_ids = en_retard.get().and_then(|r| r.ok()).unwrap_or_default();
                    view! {
                        <ul class="rhe-liste">
                            {l.into_iter().map(|e| {
                                let id = e.id;
                                let nom = ps.iter().find(|p| p.id == e.payeur_id).map(|p| p.libelle.clone()).unwrap_or_else(|| "Payeur".to_string());
                                let retard = e.en_retard || en_retard_ids.contains(&id);
                                let titre = titre_etat(&e, &nom);
                                let etat = e.etat.clone();
                                let peut_exporter = moteur.get().peut_exporter_etats_rh();
                                let (c, a, r, ac, rec) = (peut_controler(&etat) && peut_exporter, peut_arreter(&etat), peut_remettre(&etat) && peut_exporter, peut_accuser(&etat) && peut_exporter, peut_rectifier(&etat) && peut_exporter);
                                view! {
                                    <li class="rhe-ligne">
                                        <strong>{titre}</strong>
                                        <Badge libelle=libelle_etat(&etat) ton=ton_etat(&etat, retard)/>
                                        {retard.then(|| view! { <Badge libelle="En retard" ton=ton_etat(&etat, true)/> })}
                                        <span class="texte-attenue">{phrase_lignes(e.lignes.len())}</span>
                                        {(c && peut_exporter).then(|| view! { <AjouterLigne etat=id mois=e.mois ecriture=ecriture/> })}
                                        {c.then(|| view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    let anomalies = session::client().rh_controler_etat(id).await?;
                                                    let phrase = phrase_controle(&anomalies);
                                                    controle.set(Some((id, anomalies)));
                                                    Ok(phrase)
                                                });
                                            })>"Contrôler"</Bouton>
                                        })}
                                        {(a && moteur.get().peut_arreter_etats_rh()).then(|| view! {
                                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().rh_arreter_etat(id).await?;
                                                    Ok("État arrêté : il ne se modifie plus.".to_string())
                                                });
                                            })>"Arrêter l'état"</Bouton>
                                        })}
                                        {r.then(|| view! {
                                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let reference = accuse_ref.get_untracked();
                                                ecriture.lancer(async move {
                                                    let t = reference.trim().to_string();
                                                    session::client().rh_remettre_etat(id, (!t.is_empty()).then_some(t.as_str())).await?;
                                                    Ok("État marqué remis au payeur.".to_string())
                                                });
                                            })>"Marquer remis"</Bouton>
                                        })}
                                        {ac.then(|| view! {
                                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let reference = accuse_ref.get_untracked();
                                                ecriture.lancer(async move {
                                                    if reference.trim().is_empty() {
                                                        return Err(ent_web_api::ApiError::Invalide("Saisissez la référence de l'accusé du payeur.".to_string()));
                                                    }
                                                    session::client().rh_accuser_etat(id, reference.trim()).await?;
                                                    Ok("Accusé de réception enregistré.".to_string())
                                                });
                                            })>"Enregistrer l'accusé"</Bouton>
                                        })}
                                        {rec.then(|| view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().rh_rectifier_etat(id).await?;
                                                    Ok("État rectificatif ouvert.".to_string())
                                                });
                                            })>"Ouvrir un rectificatif"</Bouton>
                                        })}
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                let l = session::client().rh_contestations_etat(id).await?;
                                                let n = l.len();
                                                contestations.set(Some((id, l)));
                                                Ok(match n { 0 => "Aucune contestation.".to_string(), 1 => "1 contestation.".to_string(), n => format!("{n} contestations.") })
                                            });
                                        })>"Contestations"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {move || controle.get().map(|(_, anomalies)| view! {
                <Alerte niveau=if anomalies.is_empty() { Niveau::Succes } else { Niveau::Avertissement } titre=phrase_controle(&anomalies)/>
                <ul class="rhe-liste">
                    {anomalies.into_iter().map(|a| view! { <li class="rhe-ligne">{libelle_anomalie(&a.code)}</li> }).collect_view()}
                </ul>
            })}
            {move || contestations.get().map(|(_, l)| view! {
                <ul class="rhe-liste">
                    {l.into_iter().map(|c| {
                        let cid = c.id;
                        view! {
                            <li class="rhe-ligne">
                                <strong>{c.objet.clone()}</strong>
                                {match c.reponse.clone() {
                                    Some(r) => view! { <span>{format!("Réponse : {r}")}</span> }.into_any(),
                                    None => view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            let texte = reponse.get_untracked();
                                            ecriture.lancer(async move {
                                                if !objet_valide(&texte) {
                                                    return Err(ent_web_api::ApiError::Invalide("La réponse fait de 3 à 300 caractères.".to_string()));
                                                }
                                                session::client().rh_traiter_contestation(cid, texte.trim()).await?;
                                                contestations.set(None);
                                                Ok("Réponse enregistrée.".to_string())
                                            });
                                        })>"Répondre"</Bouton>
                                    }.into_any(),
                                }}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
}

#[component]
pub fn PageMonEtatService() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Mon état de service"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Mon état de service".to_string()
            sous_titre="Ce que ScolIA va transmettre à votre employeur payeur ce mois-ci. Contestez ce qui ne va pas avant l'arrêté.".to_string()
        />
        {move || if droits.get().personnel {
            view! { <MonEtat/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
        }}
    }
}

#[component]
fn MonEtat() -> impl IntoView {
    let mois = RwSignal::new(premier_du_mois(aujourdhui()));
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let objet = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let (_, m) = (version.get(), mois.get());
        async move { session::client().rh_mon_etat_service(m).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="rhe-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_precedent(*m)))>"Mois précédent"</Bouton>
            <strong>{move || mois_en_lettres(mois.get())}</strong>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_suivant(*m)))>"Mois suivant"</Bouton>
        </div>
        <div class="rhe-actions">
            <ChampTexte id="mes-objet" libelle="Ce qui ne va pas (3 à 300 caractères)" valeur=objet/>
        </div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de mon état de service…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à ce jour" message="Aucun état de service n'est préparé à votre nom pour ce mois."/> }.into_any(),
            Some(Ok(l)) => view! {
                {l.into_iter().map(|e| {
                    let etat_id = e.etat_id;
                    let contestable = peut_controler(&e.etat);
                    view! {
                        <section class="rhe-section">
                            <h2 class="vs-section-titre">{format!("{} — {}", mois_en_lettres(e.mois), libelle_etat(&e.etat))}</h2>
                            <ul class="rhe-liste">
                                {e.lignes.into_iter().map(|l| {
                                    let ligne = l.id;
                                    view! {
                                        <li class="rhe-ligne">
                                            <span>{phrase_ligne(&l)}</span>
                                            {contestable.then(|| view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let texte = objet.get_untracked();
                                                ecriture.lancer(async move {
                                                    if !objet_valide(&texte) {
                                                        return Err(ent_web_api::ApiError::Invalide("Expliquez en 3 à 300 caractères ce qui ne va pas.".to_string()));
                                                    }
                                                    session::client().rh_contester_etat(etat_id, Some(ligne), texte.trim()).await?;
                                                    objet.set(String::new());
                                                    Ok("Contestation enregistrée : la gestion va vous répondre.".to_string())
                                                });
                                            })>"Contester cette ligne"</Bouton>
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        </section>
                    }
                }).collect_view()}
            }.into_any(),
        }}
    }
}
