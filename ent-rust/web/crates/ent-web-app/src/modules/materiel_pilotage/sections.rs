//! Sections de la page de pilotage : indicateurs, déclaration CFC, conformité.

use ent_types::materiel_pilotage::*;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;

use super::modele::{composer_durees, objet_consultation, urgence, valeurs, DUREES, GENRES};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn Indicateurs(i: IndicateursDto) -> impl IntoView {
    view! {
        <section aria-labelledby="pil-indicateurs">
            <h2 id="pil-indicateurs" class="vs-section-titre">"Indicateurs"</h2>
            <ul class="voy-liste voy-liste--simple">
                <li class="voy-ligne">{format!("Clés dehors : {} dont {} en retard", i.cles_dehors, i.cles_en_retard)}</li>
                <li class="voy-ligne">{format!("Casiers occupés : {} sur {}", i.casiers_occupes, i.casiers_actifs)}</li>
                <li class="voy-ligne">{format!("Sécurité : {} contrôle(s) et {} prescription(s) échus, {} danger(s) grave(s) ouvert(s)", i.controles_echus, i.prescriptions_echues, i.dangers_ouverts)}</li>
                {i.demandes.into_iter().map(|d| {
                    let delai = d.jours_moyens_resolution.map(|j| format!(", résolues en {j:.1} jour(s) en moyenne")).unwrap_or_default();
                    view! { <li class="voy-ligne">{format!("{} : {} ouverte(s), {} hors délai{delai}", urgence(&d.urgence), d.ouvertes, d.en_depassement)}</li> }
                }).collect_view()}
            </ul>
            <h3>"Copies imprimées cette année"</h3>
            {i.copies.is_empty().then(|| view! { <p class="texte-attenue">"Aucune copie imprimée."</p> })}
            <ul class="voy-liste voy-liste--simple">
                {i.copies.into_iter().map(|c| view! {
                    <li class="voy-ligne">{format!("{} · {} · {} : {} copie(s), {} demande(s)", c.mois.format("%m/%Y"), c.site, if c.couleur { "couleur" } else { "noir et blanc" }, c.copies, c.demandes)}</li>
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
pub fn Cfc(t: CfcTableauDto, ecriture: Ecriture) -> impl IntoView {
    let du = RwSignal::new(String::new());
    let effectif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let tranche = t.tranche_pages;
    let autre: i16 = if tranche == 100 { 180 } else { 100 };
    view! {
        <section aria-labelledby="pil-cfc">
            <h2 id="pil-cfc" class="vs-section-titre">"Photocopies d'œuvres protégées (CFC)"</h2>
            <p>{format!("Tranche souscrite : {tranche} pages par élève et par an.")}</p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().pilotage_cfc_reglage(&CfcReglageDto { tranche_pages: autre }).await?;
                    Ok("Tranche enregistrée.".to_string())
                })
            })>{format!("Passer à la tranche de {autre} pages")}</Bouton>
            <ul class="voy-liste voy-liste--simple">
                {t.compteurs.into_iter().map(|c| {
                    let alerte = if c.pages_par_eleve > i64::from(tranche) { " — tranche dépassée" } else { "" };
                    view! { <li class="voy-ligne">{format!("{} : {} page(s) par élève{alerte}", c.libelle, c.pages_par_eleve)}</li> }
                }).collect_view()}
            </ul>
            {(t.extraits_sans_classe > 0).then(|| view! {
                <p class="texte-attenue">{format!("{} extrait(s) imprimé(s) sans classe désignée, non comptés par élève.", t.extraits_sans_classe)}</p>
            })}
            <ul class="voy-liste voy-liste--simple">
                {t.periodes.into_iter().map(|p| {
                    let id = p.id;
                    view! {
                        <li class="voy-ligne">
                            <span>{format!("Déclaration du {} au {} ({} élèves)", p.du.format("%d/%m/%Y"), p.au.format("%d/%m/%Y"), p.effectif_declare)}</span>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    let e = session::client().pilotage_cfc_export(id).await?;
                                    enregistrer_telechargement(&e.nom_fichier, "text/csv;charset=utf-8", e.csv.as_bytes())
                                        .map_err(ApiError::Invalide)?;
                                    Ok("Export téléchargé.".to_string())
                                })
                            })>"Exporter"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <details>
                <summary>"L'établissement est tiré dans l'échantillon : ouvrir une période"</summary>
                <ChampTexte id="pil-du" libelle="Premier jour (quatre semaines)" valeur=du genre="date"/>
                <ChampTexte id="pil-effectif" libelle="Nombre d'élèves déclaré" valeur=effectif genre="number"/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match (du.get_untracked().parse(), effectif.get_untracked().trim().parse()) {
                        (Ok(d), Ok(n)) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().pilotage_cfc_periode_creer(&CfcPeriodeSaisieDto { du: d, effectif_declare: n }).await?;
                                Ok("Période ouverte.".to_string())
                            })
                        }
                        _ => erreur.set(Some("Indiquez la date et le nombre d'élèves.".to_string())),
                    }
                })>"Ouvrir la période"</Bouton>
            </details>
        </section>
    }
}

#[component]
pub fn MesOeuvres(m: CfcMesOeuvresDto, ecriture: Ecriture) -> impl IntoView {
    let genre = RwSignal::new("livre".to_string());
    let titre = RwSignal::new(String::new());
    let auteur = RwSignal::new(String::new());
    let editeur = RwSignal::new(String::new());
    let pages = RwSignal::new(String::new());
    let exemplaires = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let genres: Vec<(String, String)> = GENRES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    m.periode.map(|p| view! {
        <section aria-labelledby="pil-mes-oeuvres">
            <h2 id="pil-mes-oeuvres" class="vs-section-titre">"Ma déclaration de copies"</h2>
            <p>{format!("Période du {} au {}. Vos demandes imprimées sont déjà reprises : ajoutez les copies faites autrement.", p.du.format("%d/%m/%Y"), p.au.format("%d/%m/%Y"))}</p>
            <ul class="voy-liste voy-liste--simple">
                {m.oeuvres.into_iter().map(|o| {
                    let texte = format!("{} · {} page(s) × {}", o.titre, o.pages_copiees, o.exemplaires);
                    view! {
                        <li class="voy-ligne">
                            <span>{texte}</span>
                            {o.ligne_id.map(|id| view! {
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().pilotage_cfc_ligne_retirer(id).await?;
                                        Ok("Ligne retirée.".to_string())
                                    })
                                })>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            <Selection id="pil-genre" libelle="Genre" valeur=genre options=genres/>
            <ChampTexte id="pil-titre" libelle="Titre" valeur=titre/>
            <ChampTexte id="pil-auteur" libelle="Auteur" valeur=auteur/>
            <ChampTexte id="pil-editeur" libelle="Éditeur" valeur=editeur/>
            <ChampTexte id="pil-pages" libelle="Pages copiées par exemplaire" valeur=pages genre="number"/>
            <ChampTexte id="pil-exemplaires" libelle="Nombre d'exemplaires" valeur=exemplaires genre="number"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match (pages.get_untracked().trim().parse(), exemplaires.get_untracked().trim().parse()) {
                    (Ok(pc), Ok(ex)) => {
                        erreur.set(None);
                        let s = CfcLigneSaisieDto {
                            genre: genre.get_untracked(),
                            titre: titre.get_untracked(),
                            auteur: Some(auteur.get_untracked()).filter(|x| !x.trim().is_empty()),
                            editeur: Some(editeur.get_untracked()).filter(|x| !x.trim().is_empty()),
                            pages_copiees: pc,
                            exemplaires: ex,
                        };
                        ecriture.lancer(async move {
                            session::client().pilotage_cfc_ligne_ajouter(&s).await?;
                            Ok("Œuvre ajoutée.".to_string())
                        })
                    }
                    _ => erreur.set(Some("Indiquez les pages et les exemplaires.".to_string())),
                }
            })>"Ajouter"</Bouton>
        </section>
    })
}

#[component]
pub fn MesDonnees(d: DonneesPersonneDto) -> impl IntoView {
    view! {
        <details>
            <summary>"Ce que le matériel conserve à mon sujet"</summary>
            {d.sections.into_iter().map(|s| view! {
                <h3>{s.titre}</h3>
                {s.lignes.is_empty().then(|| view! { <p class="texte-attenue">"Rien."</p> })}
                <ul class="voy-liste voy-liste--simple">
                    {s.lignes.into_iter().map(|l| view! { <li class="voy-ligne">{l}</li> }).collect_view()}
                </ul>
            }).collect_view()}
        </details>
    }
}

#[component]
pub fn Conservation(c: ConservationEtatDto, ecriture: Ecriture) -> impl IntoView {
    let champs = valeurs(&c.durees).map(|v| RwSignal::new(v.to_string()));
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="pil-durees">
            <h2 id="pil-durees" class="vs-section-titre">"Durées de conservation"</h2>
            <p>{if c.enregistree {
                "Durées enregistrées pour l'établissement, en mois."
            } else {
                "Valeurs proposées, à confirmer avec le délégué à la protection des données. Rien n'est supprimé tant qu'elles ne sont pas enregistrées."
            }}</p>
            {DUREES.iter().zip(champs).enumerate().map(|(i, ((libelle, _, _, supprime), valeur))| {
                let libelle = if *supprime { (*libelle).to_string() } else { format!("{libelle} (pas encore de suppression automatique)") };
                if c.modifiable {
                    view! { <ChampTexte id=format!("pil-duree-{i}") libelle=libelle valeur=valeur inputmode="numeric"/> }.into_any()
                } else {
                    view! { <p>{format!("{libelle} : {} mois", valeur.get_untracked())}</p> }.into_any()
                }
            }).collect_view()}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            {c.modifiable.then(|| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_durees(&champs.map(|s| s.get_untracked())) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(d) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().pilotage_conservation_regler(&d).await?;
                                Ok("Durées enregistrées.".to_string())
                            })
                        }
                    }
                })>"Enregistrer les durées"</Bouton>
            })}
        </section>
    }
}

#[component]
pub fn Purge(p: PurgeDto, ecriture: Ecriture) -> impl IntoView {
    let confirme = RwSignal::new(false);
    let total = p.total();
    view! {
        <section aria-labelledby="pil-purge">
            <h2 id="pil-purge" class="vs-section-titre">"Conservation"</h2>
            <p>{format!("Durée dépassée : {} prêt(s), {} casier(s), {} réservation(s). Les éléments gelés sont exclus.", p.prets, p.casiers, p.reservations)}</p>
            {(!p.active).then(|| view! { <p role="status">"La suppression est éteinte : aucune durée de conservation n'est enregistrée pour l'établissement."</p> })}
            {(p.active && total > 0).then(|| view! {
                {move || if confirme.get() {
                    view! {
                        <p role="alert">"La suppression est définitive."</p>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                let r = session::client().pilotage_purger(total).await?;
                                Ok(format!("{} élément(s) supprimé(s).", r.total()))
                            })
                        })>"Confirmer la suppression"</Bouton>
                    }.into_any()
                } else {
                    view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirme.set(true))>"Supprimer ces éléments"</Bouton>
                    }.into_any()
                }}
            })}
        </section>
    }
}

#[component]
pub fn Journal(l: Vec<ConsultationDto>) -> impl IntoView {
    view! {
        <details>
            <summary>"Journal des consultations sensibles"</summary>
            {l.is_empty().then(|| view! { <p class="texte-attenue">"Aucune consultation."</p> })}
            <ul class="voy-liste voy-liste--simple">
                {l.into_iter().map(|c| view! {
                    <li class="voy-ligne">{format!("{} · {} · {}{}", c.quand.format("%d/%m/%Y %H:%M UTC"), c.qui, objet_consultation(&c.objet), c.detail.map(|d| format!(" ({d})")).unwrap_or_default())}</li>
                }).collect_view()}
            </ul>
        </details>
    }
}
