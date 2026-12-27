//! Fiche d'un contrôle : « C'est fait », réserves, pièces, réglages.

use base64::Engine;
use ent_types::batiment::*;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, Niveau, Selection, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{corrigeables, date_saisie, jour, periodicite};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn facultatif(s: RwSignal<String>) -> Option<String> {
    let v = s.get_untracked().trim().to_string();
    (!v.is_empty()).then_some(v)
}

#[component]
pub fn Fiche(
    id: Uuid,
    tableau: StoredValue<BatimentTableauDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let detail = LocalResource::new(move || {
        version.get();
        async move { session::client().batiment_controle(id).await }
    });
    let ici = Callback::new(move |_| {
        version.update(|v| *v += 1);
        recharger.run(());
    });
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la fiche…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Detail d=d tableau=tableau recharger=ici/> }.into_any(),
        }}
    }
}

#[component]
fn Detail(
    d: ControleDetailDto,
    tableau: StoredValue<BatimentTableauDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let id = d.controle.id;
    let gerer = d.peut_gerer;
    let exercice = d.controle.famille == "exercice";
    let titre = d.controle.libelle.clone();
    let ecriture = Ecriture::nouveau(recharger);
    let controle = StoredValue::new(d.controle.clone());
    let passages = StoredValue::new(corrigeables(&d.passages));
    // Lever une réserve est définitif : une seule fenêtre de confirmation pour toute la fiche.
    let a_lever = RwSignal::new(None::<Uuid>);
    let confirmer = RwSignal::new(false);
    // La fiche s'ouvre sous la liste : on l'amène à l'écran.
    let ancre = NodeRef::<leptos::html::Section>::new();
    Effect::new(move |_| {
        if let Some(s) = ancre.get() {
            s.scroll_into_view();
        }
    });
    view! {
        <section class="classe-section" aria-label="Fiche du contrôle" node_ref=ancre>
            <h2>{titre}</h2>
            {d.controle.reference_texte.clone().map(|r| view! { <p>{r}</p> })}
            {gerer.then(|| view! { <Fait id=id exercice=exercice passages=passages.get_value() tableau=tableau recharger=recharger/> })}
            <h3>"Passages"</h3>
            {d.passages.is_empty().then(|| view! { <p>"Aucun passage saisi."</p> })}
            <ul class="ui-liste">
                {d.passages.into_iter().map(|p| {
                    let resume = format!("{} · {}{}", jour(p.fait_le), libelle_de(RESULTATS, &p.resultat),
                        p.intervenant.as_deref().map(|i| format!(" · {i}")).unwrap_or_default());
                    let resume = if p.corrige { format!("{resume} (corrigé depuis)") } else { resume };
                    view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__principal">{resume}</span>
                            {p.observations.clone().map(|o| view! { <span>{o}</span> })}
                            <ul>
                                {p.reserves.into_iter().map(|r| {
                                    let rid = r.id;
                                    let ouverte = r.etat == "ouverte";
                                    let texte = match (r.levee_le, r.a_lever_le) {
                                        (Some(l), _) => format!("{} (levée le {})", r.libelle, jour(l)),
                                        (None, Some(e)) => format!("{} (à lever avant le {})", r.libelle, jour(e)),
                                        _ => r.libelle.clone(),
                                    };
                                    let intervention = r.intervention_id.is_some();
                                    view! {
                                        <li>{texte}
                                            {(gerer && ouverte).then(|| view! {
                                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                                    a_lever.set(Some(rid));
                                                    confirmer.set(true);
                                                })>"Lever la réserve"</Bouton>
                                            })}
                                            {(gerer && ouverte && !intervention).then(|| view! {
                                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().batiment_intervention(rid).await?;
                                                    Ok("Demande d'intervention ouverte.".to_string())
                                                }))>"Demander une intervention"</Bouton>
                                            })}
                                            {intervention.then_some(" · intervention demandée")}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <Confirmation ouvert=confirmer id="bat-lever" titre="Lever la réserve"
                message="La réserve sera notée levée aujourd'hui. Ce geste ne s'annule pas."
                libelle_confirmer="Lever la réserve"
                on_confirmer=Callback::new(move |_| {
                    let Some(rid) = a_lever.get_untracked() else { return };
                    ecriture.lancer(async move {
                        session::client().batiment_lever(rid).await?;
                        Ok("Réserve levée.".to_string())
                    });
                })/>
            <h3>"Pièces"</h3>
            <ul class="ui-liste">
                {d.pieces.into_iter().map(|p| view! { <Piece p=p gerer=gerer ecriture=ecriture/> }).collect_view()}
            </ul>
            {gerer.then(|| view! { <Depot controle=id recharger=recharger/> })}
            <RetourEcriture ecriture=ecriture/>
            {gerer.then(|| view! {
                <details>
                    <summary>"Modifier ce contrôle"</summary>
                    <Formulaire controle=Some(controle.get_value()) tableau=tableau recharger=recharger/>
                </details>
            })}
        </section>
    }
}

#[component]
fn Piece(p: PieceDto, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let demandee = RwSignal::new(false);
    let confirmer = RwSignal::new(false);
    let fichier = LocalResource::new(move || {
        let d = demandee.get();
        async move {
            match d {
                false => None,
                true => Some(session::client().batiment_piece(id).await),
            }
        }
    });
    view! {
        <li class="ui-liste__element">
            <span class="ui-liste__principal">{p.nom.clone()}</span>
            {move || match fichier.get().flatten() {
                Some(Ok(f)) => view! { <a href=format!("data:{};base64,{}", f.mime, f.contenu_base64) download=f.nom.clone()>"Enregistrer"</a> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fichier.refetch())/> }.into_any(),
                None => view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demandee.set(true))>"Télécharger"</Bouton> }.into_any(),
            }}
            {gerer.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>"Retirer"</Bouton>
                <Confirmation ouvert=confirmer id=format!("bat-piece-{id}") titre="Retirer la pièce"
                    message="Le fichier ne sera plus proposé sur cette fiche."
                    libelle_confirmer="Retirer"
                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().batiment_piece_retirer(id).await?;
                        Ok("Pièce retirée.".to_string())
                    }))/>
            })}
        </li>
    }
}

#[cfg(target_arch = "wasm32")]
async fn lire_fichier(champ: NodeRef<leptos::html::Input>) -> Option<(String, String, Vec<u8>)> {
    let f = champ.get_untracked()?.files()?.get(0)?;
    let tampon = wasm_bindgen_futures::JsFuture::from(f.array_buffer())
        .await
        .ok()?;
    let octets = leptos::web_sys::js_sys::Uint8Array::new(&tampon).to_vec();
    Some((f.name(), f.type_(), octets))
}

#[cfg(not(target_arch = "wasm32"))]
async fn lire_fichier(_champ: NodeRef<leptos::html::Input>) -> Option<(String, String, Vec<u8>)> {
    None
}

#[component]
fn Depot(controle: Uuid, recharger: Callback<()>) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let ecriture = Ecriture::nouveau(recharger);
    let envoyer = move |_| {
        ecriture.lancer(async move {
            let (nom, mime, octets) = lire_fichier(champ)
                .await
                .ok_or_else(|| ent_web_api::ApiError::Decodage("Choisissez un fichier.".into()))?;
            let b = PieceBody {
                nom,
                mime: (!mime.is_empty()).then_some(mime),
                contenu_base64: base64::engine::general_purpose::STANDARD.encode(octets),
                passage_id: None,
            };
            session::client()
                .batiment_piece_ajouter(controle, &b)
                .await?;
            Ok("Fichier ajouté.".to_string())
        });
    };
    view! {
        <label for="bat-piece" class="ui-champ__libelle">"Ajouter un rapport (PDF ou image)"</label>
        <input id="bat-piece" class="ui-champ__controle" type="file" accept="application/pdf,image/*" node_ref=champ/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Envoyer"</Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}

/// « C'est fait » : date, résultat, réserves ; la prochaine date est calculée par le serveur si elle est laissée vide.
#[component]
fn Fait(
    id: Uuid,
    exercice: bool,
    passages: Vec<PassageDto>,
    tableau: StoredValue<BatimentTableauDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let resultat = RwSignal::new("conforme".to_string());
    let intervenant = RwSignal::new(String::new());
    let observations = RwSignal::new(String::new());
    let reserves = RwSignal::new(String::new());
    let lever_avant = RwSignal::new(String::new());
    let prochaine = RwSignal::new(String::new());
    let alerte = RwSignal::new(String::new());
    let corrige = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(recharger);
    let mut options_corrige = vec![(
        String::new(),
        "Aucun : c'est un nouveau passage".to_string(),
    )];
    options_corrige.extend(passages.iter().map(|p| {
        (
            p.id.to_string(),
            format!(
                "{} · {}",
                jour(p.fait_le),
                libelle_de(RESULTATS, &p.resultat)
            ),
        )
    }));
    let a_corriger = StoredValue::new(passages);
    // Corriger un passage reprend ce qui avait été saisi ; il ne reste qu'à changer l'erreur.
    Effect::new(move |_| {
        let c = corrige.get().parse::<Uuid>().ok();
        if let Some(p) = a_corriger.with_value(|l| l.iter().find(|p| Some(p.id) == c).cloned()) {
            date.set(p.fait_le.format("%Y-%m-%d").to_string());
            resultat.set(p.resultat);
            intervenant.set(p.intervenant.unwrap_or_default());
            observations.set(p.observations.unwrap_or_default());
        }
    });
    let exercices = if exercice {
        tableau.with_value(|t| t.exercices.clone())
    } else {
        Vec::new()
    };
    let propositions = StoredValue::new(exercices.clone());
    // Choisir un exercice préremplit sa date ; la personne valide.
    Effect::new(move |_| {
        let a = alerte.get().parse::<Uuid>().ok();
        if let Some(x) =
            propositions.with_value(|l| l.iter().find(|x| Some(x.alerte_id) == a).cloned())
        {
            date.set(x.jour.format("%Y-%m-%d").to_string());
            resultat.set("sans_objet".to_string());
        }
    });
    let valider = move |_| {
        let Some(fait_le) = date_saisie(&date.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Indiquez la date du passage.".into()));
            return;
        };
        let avant = date_saisie(&lever_avant.get_untracked());
        let b = PassageBody {
            fait_le,
            resultat: resultat.get_untracked(),
            intervenant: facultatif(intervenant),
            observations: facultatif(observations),
            prochaine_le: date_saisie(&prochaine.get_untracked()),
            alerte_id: alerte.get_untracked().parse().ok(),
            corrige_passage_id: corrige.get_untracked().parse().ok(),
            reserves: reserves
                .get_untracked()
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(|l| ReserveSaisie {
                    libelle: l.to_string(),
                    a_lever_le: avant,
                })
                .collect(),
        };
        ecriture.lancer(async move {
            session::client().batiment_passage(id, &b).await?;
            Ok("Passage enregistré.".to_string())
        });
    };
    let options_resultat: Vec<(String, String)> = RESULTATS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let mut options_exercice = vec![(String::new(), "Aucun".to_string())];
    options_exercice.extend(exercices.iter().map(|x| {
        (
            x.alerte_id.to_string(),
            format!("{} du {}", x.genre, jour(x.jour)),
        )
    }));
    view! {
        <details>
            <summary>"C'est fait"</summary>
            {(options_corrige.len() > 1).then(|| view! {
                <Selection id="bat-corrige" libelle="Corriger un passage déjà saisi" valeur=corrige options=options_corrige/>
            })}
            {(!exercices.is_empty()).then(|| view! {
                <Selection id="bat-exercice" libelle="Reprendre un exercice terminé" valeur=alerte options=options_exercice/>
            })}
            <ChampTexte id="bat-fait-le" libelle="Fait le" genre="date" valeur=date/>
            <Selection id="bat-resultat" libelle="Résultat" valeur=resultat options=options_resultat/>
            <ChampTexte id="bat-intervenant" libelle="Intervenant" valeur=intervenant/>
            <ZoneTexte id="bat-observations" libelle="Observations" valeur=observations/>
            <ZoneTexte id="bat-reserves" libelle="Réserves à lever, une par ligne" valeur=reserves/>
            <ChampTexte id="bat-lever-avant" libelle="À lever avant le" genre="date" valeur=lever_avant/>
            <ChampTexte id="bat-prochaine" libelle="Prochaine date (vide : calculée d'après la périodicité)" genre="date" valeur=prochaine/>
            <Alerte niveau=Niveau::Info titre="Un passage ne se modifie pas : on le corrige par un nouveau. Ses réserves encore ouvertes sont reprises."/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Enregistrer le passage"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

#[component]
pub fn Formulaire(
    controle: Option<ControleDto>,
    tableau: StoredValue<BatimentTableauDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let c = controle.as_ref();
    let texte = |s: Option<String>| RwSignal::new(s.unwrap_or_default());
    let libelle = texte(c.map(|c| c.libelle.clone()));
    let famille = RwSignal::new(c.map_or_else(|| "incendie".to_string(), |c| c.famille.clone()));
    let batiment = texte(c.and_then(|c| c.batiment_id).map(|i| i.to_string()));
    let mois = texte(c.and_then(|c| c.periodicite_mois).map(|m| m.to_string()));
    let prochaine = texte(
        c.and_then(|c| c.prochaine_le)
            .map(|d| d.format("%Y-%m-%d").to_string()),
    );
    let rappel = RwSignal::new(c.map_or(60, |c| c.rappel_jours).to_string());
    let responsable = texte(c.and_then(|c| c.responsable_user_id).map(|i| i.to_string()));
    let prestataire = texte(c.and_then(|c| c.prestataire.clone()));
    let reference = texte(c.and_then(|c| c.reference_texte.clone()));
    let actif = RwSignal::new(c.is_none_or(|c| c.actif));
    let id = c.map(|c| c.id);
    let version = c.map(|c| c.version);
    let contrat = c.and_then(|c| c.cg_contrat_id);
    let ecriture = Ecriture::nouveau(recharger);
    let (batiments, personnels) =
        tableau.with_value(|t| (t.batiments.clone(), t.personnels.clone()));
    let choix = |vide: &str, l: Vec<ChoixDto>| {
        let mut o = vec![(String::new(), vide.to_string())];
        o.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
        o
    };
    let familles: Vec<(String, String)> = FAMILLES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let cle = id.map_or_else(|| "nouveau".to_string(), |i| i.to_string());
    let envoyer = move |_| {
        let Some(periodicite_mois) = periodicite(&mois.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Périodicité : un nombre de mois, ou rien.".into()));
            return;
        };
        let b = ControleBody {
            batiment_id: batiment.get_untracked().parse().ok(),
            famille: famille.get_untracked(),
            libelle: libelle.get_untracked(),
            periodicite_mois,
            prochaine_le: date_saisie(&prochaine.get_untracked()),
            rappel_jours: rappel.get_untracked().trim().parse().unwrap_or(60),
            responsable_user_id: responsable.get_untracked().parse().ok(),
            prestataire: facultatif(prestataire),
            reference_texte: facultatif(reference),
            cg_contrat_id: contrat,
            actif: actif.get_untracked(),
            version,
        };
        ecriture.lancer(async move {
            session::client().batiment_enregistrer(id, &b).await?;
            Ok("Contrôle enregistré.".to_string())
        });
    };
    view! {
        <ChampTexte id=format!("bat-{cle}-libelle") libelle="Libellé" valeur=libelle/>
        <Selection id=format!("bat-{cle}-famille") libelle="Famille" valeur=famille options=familles/>
        <Selection id=format!("bat-{cle}-bat") libelle="Bâtiment" valeur=batiment options=choix("Tout le site", batiments)/>
        <ChampTexte id=format!("bat-{cle}-mois") libelle="Périodicité en mois (vide : une seule fois)" genre="number" valeur=mois/>
        <ChampTexte id=format!("bat-{cle}-date") libelle="Prochaine date" genre="date" valeur=prochaine/>
        <ChampTexte id=format!("bat-{cle}-rappel") libelle="Rappel, en jours avant" genre="number" valeur=rappel/>
        <Selection id=format!("bat-{cle}-resp") libelle="Responsable" valeur=responsable options=choix("La file « Bâtiment »", personnels)/>
        <ChampTexte id=format!("bat-{cle}-presta") libelle="Prestataire" valeur=prestataire/>
        <ChampTexte id=format!("bat-{cle}-ref") libelle="Texte ou référence" valeur=reference/>
        <Case id=format!("bat-{cle}-actif") libelle="Suivi actif (un contrôle ne se supprime pas)" coche=actif/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}
