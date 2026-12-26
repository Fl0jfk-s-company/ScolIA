//! Fusion de deux fiches et annulation (`/web/fiches/fusions`, ELV-23 et ELV-24). Avec `?a=…&b=…` :
//! aperçu (rien n'est écrit), conflits à regarder, puis confirmation. Sans paramètre : les fusions
//! faites, annulables 30 jours. Réservé au droit `eleves.fusionner` ; le serveur juge chaque geste.

use ent_types::fusion::{ApercuFusionDto, FusionDto, FusionnerBody, LigneModifieeDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, Dialogue, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use super::doublons::FicheComparee;
use super::modele::designation_comparaison;
use super::modele_fusion::{
    libelle_avertissement, libelle_difference, libelle_motif_fusion, peut_annuler, peut_fusionner,
    phrase_confirmation, total_deplaces, MOTIFS_FUSION,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageFusionsEleves() -> impl IntoView {
    let query = use_query_map();
    let paire = Memo::new(move |_| {
        query.with(|q| {
            let a = q.get("a").and_then(|s| s.parse::<Uuid>().ok());
            let b = q.get("b").and_then(|s| s.parse::<Uuid>().ok());
            a.zip(b)
        })
    });
    view! {
        <Title text="Fusion de fiches"/>
        <EnTetePage
            surtitre="Qualité des fiches".to_string()
            titre="Fusion de fiches".to_string()
            sous_titre="Réunir deux fiches d'une même personne, ou revenir sur une fusion.".to_string()
        />
        <nav class="qualite-liens" aria-label="Qualité des fiches">
            <a href=navigation::FICHES_DOUBLONS>"Doublons probables"</a>
            <a href=navigation::FICHES_FUSIONS>"Fusions faites"</a>
            <a href=navigation::ELEVES>"Liste des élèves"</a>
        </nav>
        {move || match paire.get() {
            Some((a, b)) => view! { <Apercu a=a b=b/> }.into_any(),
            None => view! { <Historique/> }.into_any(),
        }}
    }
}

#[component]
fn Apercu(a: Uuid, b: Uuid) -> impl IntoView {
    let inverse = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    let ids = move || if inverse.get() { (b, a) } else { (a, b) };
    let apercu = LocalResource::new(move || {
        let (absorbe, conserve) = ids();
        let _ = version.get();
        async move {
            session::client()
                .apercu_fusion_eleves(absorbe, conserve)
                .await
        }
    });
    let motif = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let vus = RwSignal::new(false);
    let ouvert = RwSignal::new(false);
    let lu = RwSignal::new(None::<ApercuFusionDto>);
    let faite = RwSignal::new(None::<Uuid>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let fusionner = Callback::new(move |_| {
        ouvert.set(false);
        let Some(p) = lu.get_untracked() else {
            return;
        };
        let libre = texte.get_untracked().trim().to_string();
        let body = FusionnerBody {
            absorbe_id: p.absorbe.id,
            conserve_id: p.conserve.id,
            motif_code: motif.get_untracked(),
            motif: (!libre.is_empty()).then_some(libre),
            conflits_acquittes: if vus.get_untracked() {
                p.conflits.clone()
            } else {
                Vec::new()
            },
        };
        ecriture.lancer(async move {
            let r = session::client().fusionner_eleves(&body).await?;
            if r.fusion.is_none() {
                vus.set(false);
                version.update(|v| *v += 1);
                return Err(ApiError::Conflit(
                    "de nouveaux conflits sont apparus, relisez l'aperçu".into(),
                ));
            }
            faite.set(Some(body.conserve_id));
            Ok("Fiches fusionnées.".to_string())
        });
    });
    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            MOTIFS_FUSION
                .iter()
                .map(|(v, l)| (v.to_string(), l.to_string())),
        )
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match faite.get() {
            Some(conserve) => view! {
                <Alerte niveau=Niveau::Succes titre="Les deux fiches sont réunies.">
                    <p>
                        <a href=format!("{}/{conserve}", navigation::ELEVES)>"Ouvrir la fiche conservée"</a>
                        " · "
                        <a href=navigation::FICHES_FUSIONS>"Voir les fusions (annulation possible 30 jours)"</a>
                    </p>
                </Alerte>
            }.into_any(),
            None => {
                let options = options.clone();
                match apercu.get() {
                    None => view! { <Squelette lignes=6 libelle="Préparation de l'aperçu…"/> }.into_any(),
                    Some(Err(e)) => view! {
                        <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/>
                    }.into_any(),
                    Some(Ok(p)) => {
                        lu.set(Some(p.clone()));
                        let n_conflits = p.conflits.len();
                        let possible = p.possible;
                        let desactive = Signal::derive(move || {
                            occupe.get()
                                || !lu.with(|l| l.as_ref().is_some_and(|l| {
                                    peut_fusionner(l, &motif.get(), &texte.get(), vus.get())
                                }))
                        });
                        view! {
                            <div class="qualite-paire">
                                <div>
                                    <p><Badge libelle="Disparaît" ton=TonEtat::Mal/></p>
                                    <FicheComparee e=p.absorbe.clone()/>
                                </div>
                                <div>
                                    <p><Badge libelle="Conservée" ton=TonEtat::Ok/></p>
                                    <FicheComparee e=p.conserve.clone()/>
                                </div>
                            </div>
                            <div class="qualite-actions">
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    vus.set(false);
                                    inverse.update(|i| *i = !*i);
                                })>
                                    "Conserver plutôt l'autre fiche"
                                </Bouton>
                            </div>
                            {(!possible).then(|| view! {
                                <Alerte niveau=Niveau::Erreur titre="Fusion impossible : l'une des fiches est déjà fusionnée."/>
                            })}
                            {(!p.avertissements.is_empty()).then(|| {
                                let points = p.avertissements.clone();
                                view! {
                                    <Alerte niveau=Niveau::Avertissement titre="À vérifier avant de fusionner">
                                        <ul>{points.iter().map(|c| view! { <li>{libelle_avertissement(c)}</li> }).collect_view()}</ul>
                                    </Alerte>
                                }
                            })}
                            {(!p.differences.is_empty()).then(|| view! {
                                <p>{format!(
                                    "Valeurs différentes entre les deux fiches (celles de la fiche conservée restent) : {}.",
                                    p.differences.iter().map(|d| libelle_difference(d)).collect::<Vec<_>>().join(", ")
                                )}</p>
                            })}
                            <div class="ui-tableau-defile"><table class="ui-tableau">
                                <caption>"Ce que la fusion déplace"</caption>
                                <thead>
                                    <tr>
                                        <th scope="col">"Domaine"</th>
                                        <th scope="col">"Passent à la fiche conservée"</th>
                                        <th scope="col">"En conflit"</th>
                                        <th scope="col">"Restent sur l'ancienne"</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {p.lignes.iter().map(|l| view! {
                                        <tr>
                                            <th scope="row">{l.domaine.clone()}</th>
                                            <td>{l.a_deplacer}</td>
                                            <td>{l.en_conflit}</td>
                                            <td>{l.restent}</td>
                                        </tr>
                                    }).collect_view()}
                                </tbody>
                            </table></div>
                            {(n_conflits > 0).then(|| view! {
                                <Case
                                    id="fu-conflits"
                                    libelle=format!("J'ai regardé les {n_conflits} conflit(s) : la ligne de la fiche conservée l'emporte.")
                                    coche=vus
                                />
                            })}
                            <Selection id="fu-motif" libelle="Motif" valeur=motif options=options requis=true/>
                            <ZoneTexte id="fu-texte" libelle="Précision (obligatoire pour « Autre »)" valeur=texte/>
                            <Bouton variante=Variante::Danger desactive=desactive en_cours=occupe
                                on_click=Callback::new(move |_| ouvert.set(true))>
                                "Fusionner les deux fiches"
                            </Bouton>
                        }.into_any()
                    }
                }
            }
        }}
        <Dialogue ouvert=ouvert titre="Fusionner les deux fiches ?" id="fu-confirmer">
            <p>
                {move || lu.get().map(|p| phrase_confirmation(
                    &designation_comparaison(&p.absorbe),
                    &designation_comparaison(&p.conserve),
                    total_deplaces(&p),
                    p.conflits.len(),
                ))}
            </p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger en_cours=occupe on_click=fusionner>"Fusionner"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn Historique() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let client = session::client();
            let fusions = client.fusions_eleves(50).await?;
            let mut ids: Vec<Uuid> = fusions
                .iter()
                .flat_map(|f| [f.absorbe_id, f.conserve_id])
                .collect();
            ids.sort();
            ids.dedup();
            // Les noms sont une aide : sans eux, la liste reste utilisable.
            let noms: Vec<(Uuid, String)> = if ids.is_empty() {
                Vec::new()
            } else {
                client
                    .messagerie_libelles_eleves(&ids)
                    .await
                    .map(|l| l.into_iter().map(|x| (x.id, x.label)).collect())
                    .unwrap_or_default()
            };
            Ok::<_, ApiError>((fusions, noms))
        }
    });
    let ouvert = RwSignal::new(false);
    let cible = RwSignal::new(None::<Uuid>);
    let modifiees = RwSignal::new(Vec::<LigneModifieeDto>::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let demander = Callback::new(move |id: Uuid| {
        modifiees.set(Vec::new());
        cible.set(Some(id));
        ouvert.set(true);
    });
    let annuler = Callback::new(move |_| {
        ouvert.set(false);
        let Some(id) = cible.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            let r = session::client().annuler_fusion_eleves(id).await?;
            if r.fusion.is_none() {
                modifiees.set(r.lignes_modifiees);
                return Err(ApiError::Conflit(
                    "des éléments ont changé depuis la fusion, rien n'a été restauré".into(),
                ));
            }
            Ok("Fusion annulée : les deux fiches sont de nouveau distinctes.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || (!modifiees.with(Vec::is_empty)).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Éléments modifiés depuis la fusion">
                <ul>
                    {modifiees.get().into_iter().map(|l| {
                        let quoi = if l.raison == "absente" { "supprimé" } else { "modifié" };
                        view! { <li>{format!("{} : un élément {quoi}", l.domaine)}</li> }
                    }).collect_view()}
                </ul>
            </Alerte>
        })}
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des fusions…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok((l, _))) if l.is_empty() => view! {
                <EtatVide titre="Aucune fusion" message="Les fusions se font depuis la liste des doublons probables."/>
            }.into_any(),
            Some(Ok((l, noms))) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|f| view! { <li class="ui-liste__element"><LigneFusion f=f noms=noms.clone() demander=demander/></li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <Dialogue ouvert=ouvert titre="Annuler la fusion ?" id="fu-annuler">
            <p>"Les deux fiches redeviennent distinctes et les éléments déplacés retournent à leur fiche d'origine. Si l'un d'eux a été modifié depuis, rien n'est restauré et la liste s'affiche."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger en_cours=occupe on_click=annuler>"Annuler la fusion"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn LigneFusion(f: FusionDto, noms: Vec<(Uuid, String)>, demander: Callback<Uuid>) -> impl IntoView {
    let nom = |id: Uuid, defaut: &str| {
        noms.iter()
            .find(|(i, _)| *i == id)
            .map_or_else(|| defaut.to_string(), |(_, n)| n.clone())
    };
    let titre = format!(
        "{} absorbée dans {}",
        nom(f.absorbe_id, "Fiche absorbée"),
        nom(f.conserve_id, "fiche conservée")
    );
    let detail = format!(
        "{} · {}",
        date_heure_paris(f.fusionne_le),
        libelle_motif_fusion(&f.motif_code)
    );
    let etat = match f.annule_le {
        Some(d) => format!("Annulée le {}", date_heure_paris(d)),
        None => format!(
            "Annulable jusqu'au {}",
            date_heure_paris(f.annulable_jusqu_au)
        ),
    };
    let possible = peut_annuler(&f, chrono::Utc::now());
    let id = f.id;
    let conserve = f.conserve_id;
    let accessible = format!("Annuler la fusion : {titre}");
    view! {
        <div class="ui-liste__principal">
            <span class="ui-liste__titre">{titre}</span>
            <span class="ui-liste__detail">{detail}</span>
            <span class="ui-liste__detail">{etat}</span>
            <a href=format!("{}/{conserve}", navigation::ELEVES)>"Ouvrir la fiche conservée"</a>
        </div>
        {possible.then(|| view! {
            <Bouton variante=Variante::Secondaire libelle_accessible=accessible
                on_click=Callback::new(move |_| demander.run(id))>
                "Annuler la fusion"
            </Bouton>
        })}
    }
}
