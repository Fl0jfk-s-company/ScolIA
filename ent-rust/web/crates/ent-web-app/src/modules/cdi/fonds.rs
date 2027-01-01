//! **Le fonds** (socle 45, lot BIB5) : récolement, propositions de désherbage, registre d'inventaire et import du
//! catalogue. Rien n'est retiré ni déclaré perdu sans une décision (R-CDI12).

use base64::Engine as _;
use ent_types::cdi_campagne::{EtiquettesCdiDto, PlancheCdiDto};
use ent_types::cdi_stock::*;
use ent_web_ui::{
    Bouton, Case, ChampTexte, Confirmation, EtatVide, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{nettoyer_code, resume_recolement};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

#[component]
pub fn Fonds(cataloguer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Recolements ecriture=ecriture version=version/>
        <Desherbage/>
        <Inventaire/>
        <Etiquettes ecriture=ecriture/>
        {cataloguer.then(|| view! {
            <Import ecriture=ecriture/>
            <LotsImport ecriture=ecriture version=version/>
            <ImportUnimarc ecriture=ecriture/>
            <ExportUnimarc ecriture=ecriture/>
        })}
    }
}

/// CDI-130 : reprendre son catalogue ailleurs, sans les prêts ni les lecteurs.
#[component]
fn ExportUnimarc(ecriture: Ecriture) -> impl IntoView {
    let fichier = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cdi-export-unimarc">
            <h3 id="cdi-export-unimarc" class="vs-section-titre">"Exporter le catalogue (UNIMARC)"</h3>
            <p>"Notices et exemplaires, pour un autre logiciel de CDI ou une copie à garder."</p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let e = session::client().cdi_exporter_unimarc().await?;
                    fichier.try_set(Some(e.fichier_base64));
                    Ok("Fichier préparé.".to_string())
                })
            })>"Préparer le fichier"</Bouton>
            {move || fichier.get().map(|f| view! {
                <p><a href=format!("data:application/marc;base64,{f}") download="catalogue-cdi.iso">"Télécharger le catalogue"</a></p>
            })}
        </section>
    }
}

fn localisations() -> LocalResource<Vec<(String, String)>> {
    LocalResource::new(|| async {
        session::client()
            .cdi_localisations()
            .await
            .map(|l| {
                l.into_iter()
                    .map(|x| (x.id.to_string(), x.libelle))
                    .collect()
            })
            .unwrap_or_default()
    })
}

#[component]
fn Recolements(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let campagnes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_recolements().await }
    });
    let lieux = localisations();
    let libelle = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let choisie = RwSignal::new(None::<Uuid>);
    let ouvrir = move |_| {
        let n = NouveauRecolementCdi {
            libelle: libelle.get_untracked(),
            localisation_id: lieu.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            let r = session::client().cdi_ouvrir_recolement(&n).await?;
            choisie.try_set(Some(r.id));
            libelle.try_set(String::new());
            Ok("Campagne ouverte : scannez le rayon.".to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-recolement">
            <h3 id="cdi-recolement" class="vs-section-titre">"Récolement"</h3>
            <div class="dis-ligne">
                <ChampTexte id="cdi-rec-nom" libelle="Nom de la campagne" valeur=libelle/>
                {move || lieux.get().map(|l| view! {
                    <Selection id="cdi-rec-lieu" libelle="Rayon" valeur=lieu
                        options={std::iter::once((String::new(), "Tout le fonds".to_string())).chain(l).collect::<Vec<_>>()}/>
                })}
            </div>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(ouvrir)>"Ouvrir une campagne"</Bouton>
            {move || match campagnes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des campagnes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagnes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune campagne" message="Ouvrez une campagne pour contrôler un rayon."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|r| {
                            let id = r.id;
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} · ouverte le {} · {} scanné(s){}", r.libelle, date_longue(r.ouvert_le), r.scannes, r.clos_le.map(|d| format!(" · close le {}", date_longue(d))).unwrap_or_default())}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir"</Bouton>
                                    {move || (choisie.get() == Some(id)).then(|| view! { <Campagne id=id close=r.clos_le.is_some() ecriture=ecriture version=version/> })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Campagne(id: Uuid, close: bool, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    // Recalculé sans recharger la liste des campagnes : le champ de scan garde le focus d'un livre à l'autre.
    let scans = RwSignal::new(0u32);
    let bilan = LocalResource::new(move || {
        let _ = (version.get(), scans.get());
        async move { session::client().cdi_bilan_recolement(id).await }
    });
    let code = RwSignal::new(String::new());
    let perdus = RwSignal::new(Vec::<Uuid>::new());
    let suivi = RwSignal::new(String::new());
    let echecs = RwSignal::new(Vec::<String>::new());
    // Une douchette va plus vite que le réseau : chaque code part seul et le champ se vide tout de suite.
    let scanner = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let code_barres = match nettoyer_code(&code.get_untracked()) {
            Ok(c) => c,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        code.set(String::new());
        ecriture.erreur.set(None);
        leptos::task::spawn_local(async move {
            let s = ScanRecolementCdi { code_barres };
            match session::client().cdi_scanner_recolement(id, &s).await {
                Ok(r) => {
                    suivi.try_set(format!(
                        "{} enregistré, {} scanné(s).",
                        s.code_barres, r.scannes
                    ));
                    scans.try_update(|n| *n += 1);
                }
                Err(e) => {
                    let m = format!("{} non enregistré : {}", s.code_barres, message_echec(e));
                    echecs.try_update(|l| l.push(m));
                }
            }
        });
    };
    let confirmer = RwSignal::new(false);
    let clore = move |_| {
        let c = CloreRecolementCdi {
            perdus: perdus.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .cdi_clore_recolement(id, &c)
                .await
                .map(|()| "Campagne close.".to_string())
        });
    };
    view! {
        <div>
            {(!close).then(|| view! {
                <form class="dis-ligne" on:submit=scanner>
                    <ChampTexte id=format!("cdi-scan-{id}") libelle="Code-barres scanné" valeur=code/>
                    <button type="submit" class="ui-btn ui-btn--secondaire">"Ajouter"</button>
                </form>
                <p role="status">{move || suivi.get()}</p>
                <ul>{move || echecs.get().into_iter().map(|m| view! { <li>{m}</li> }).collect_view()}</ul>
            })}
            {move || match bilan.get() {
                None => view! { <Squelette lignes=2 libelle="Calcul du bilan…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/> }.into_any(),
                Some(Ok(b)) => {
                    let resume = resume_recolement(&b);
                    view! {
                        <p>{resume}</p>
                        {(b.manquants_total > b.manquants.len() as i64).then(|| view! {
                            <p>{format!("Seuls les {} premiers manquants sont détaillés : continuez à scanner.", b.manquants.len())}</p>
                        })}
                        {(!b.en_pret_mais_presents.is_empty()).then(|| view! {
                            <p>{format!("En prêt mais en rayon (retour oublié ?) : {}", b.en_pret_mais_presents.iter().map(|x| format!("{} ({})", x.titre, x.code_barres)).collect::<Vec<_>>().join(", "))}</p>
                        })}
                        {(!b.mal_ranges.is_empty()).then(|| view! {
                            <p>{format!("Mal rangés : {}", b.mal_ranges.iter().map(|x| format!("{} ({})", x.titre, x.code_barres)).collect::<Vec<_>>().join(", "))}</p>
                        })}
                        {(!b.inconnus.is_empty()).then(|| view! { <p>{format!("Codes inconnus : {}", b.inconnus.join(", "))}</p> })}
                        <ul class="voy-liste voy-liste--simple" aria-label="Manquants">
                            {b.manquants.iter().map(|m| {
                                let e = m.exemplaire_id;
                                let coche = RwSignal::new(false);
                                Effect::new(move |_| {
                                    let c = coche.get();
                                    perdus.update(|p| {
                                        p.retain(|x| *x != e);
                                        if c {
                                            p.push(e);
                                        }
                                    });
                                });
                                view! {
                                    <li class="voy-ligne">
                                        <span>{format!("Manquant : {} ({})", m.titre, m.code_barres)}</span>
                                        {(!close).then(|| view! { <Case id=format!("cdi-perdu-{e}") libelle="Déclarer perdu" coche=coche/> })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {(!close).then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer.set(true))>"Clore la campagne"</Bouton>
                <Confirmation ouvert=confirmer id=format!("cdi-clore-{id}") titre="Clore la campagne ?"
                    message="Les manquants cochés seront déclarés perdus. Une campagne close ne se rouvre pas."
                    libelle_confirmer="Clore" danger=true on_confirmer=Callback::new(clore)/>
            })}
        </div>
    }
}

#[component]
fn Desherbage() -> impl IntoView {
    let annees = RwSignal::new("5".to_string());
    let demande = RwSignal::new(None::<i32>);
    let liste = LocalResource::new(move || {
        let d = demande.get();
        async move {
            match d {
                Some(a) => session::client().cdi_desherbage(a).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section aria-labelledby="cdi-desherbage">
            <h3 id="cdi-desherbage" class="vs-section-titre">"Désherbage"</h3>
            <p>"Documents acquis depuis longtemps et plus empruntés. La liste propose ; le retrait se décide document par document dans sa fiche."</p>
            <ChampTexte id="cdi-des-annees" libelle="Sans emprunt depuis (années)" valeur=annees genre="number"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demande.set(annees.get_untracked().trim().parse().ok()))>"Proposer"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Recherche…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Rien à proposer" message="Aucun document ne correspond."/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| view! {
                            <li class="voy-ligne">{format!(
                                "{} ({}) · dernier prêt : {} · état : {}",
                                p.titre,
                                p.code_barres,
                                p.dernier_pret.map_or("jamais".to_string(), date_longue),
                                p.etat
                            )}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Inventaire() -> impl IntoView {
    let annee = RwSignal::new(String::new());
    Effect::new(move |_| {
        annee.set(chrono::Datelike::year(&aujourdhui()).to_string());
    });
    view! {
        <section aria-labelledby="cdi-inventaire">
            <h3 id="cdi-inventaire" class="vs-section-titre">"Registre d'inventaire"</h3>
            <ChampTexte id="cdi-inv-annee" libelle="Année" valeur=annee genre="number"/>
            <a class="ui-btn ui-btn--secondaire" download="inventaire.csv"
                href=move || format!("/web/api/cdi/inventaire/csv?annee={}", annee.get())>"Télécharger les entrées et sorties (CSV)"</a>
            " "
            <a class="ui-btn ui-btn--secondaire" download="catalogue-cdi.csv" href="/web/api/cdi/catalogue/csv">"Exporter le catalogue (CSV)"</a>
        </section>
    }
}

/// CDI-132 : la planche des codes-barres des exemplaires entrés depuis une date.
#[component]
fn Etiquettes(ecriture: Ecriture) -> impl IntoView {
    let depuis = RwSignal::new(String::new());
    let planche = RwSignal::new(None::<PlancheCdiDto>);
    Effect::new(move |_| depuis.set(aujourdhui().to_string()));
    let preparer = move |_| {
        let Ok(jour) = depuis.get_untracked().parse() else {
            ecriture
                .erreur
                .set(Some("Choisissez la date d'entrée.".into()));
            return;
        };
        let f = EtiquettesCdiDto {
            notice_id: None,
            depuis: Some(jour),
        };
        ecriture.lancer(async move {
            planche.try_set(Some(session::client().cdi_etiquettes(&f).await?));
            Ok("Planche prête.".to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-etiquettes">
            <h3 id="cdi-etiquettes" class="vs-section-titre">"Étiquettes à coller"</h3>
            <ChampTexte id="cdi-etiquettes-depuis" libelle="Exemplaires entrés depuis le" valeur=depuis genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(preparer)>"Préparer les étiquettes"</Bouton>
            {move || planche.get().map(|p| view! {
                <p>
                    <a class="ui-btn ui-btn--secondaire" download=p.nom.clone()
                        href=format!("data:application/pdf;base64,{}", p.pdf_base64)>
                        {format!("Enregistrer les {} étiquette(s)", p.nombre)}</a>
                </p>
            })}
        </section>
    }
}

#[component]
fn Import(ecriture: Ecriture) -> impl IntoView {
    let csv = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let lieux = localisations();
    let resultat = RwSignal::new(None::<(bool, ResultatImportCdi)>);
    let confirmer = RwSignal::new(false);
    let lancer = move |apercu: bool| {
        let Ok(localisation_id) = lieu.get_untracked().parse() else {
            ecriture
                .erreur
                .set(Some("Choisissez le rayon des exemplaires.".into()));
            return;
        };
        let i = ImportCatalogueCdi {
            csv: csv.get_untracked(),
            localisation_id,
            apercu,
        };
        ecriture.lancer(async move {
            let r = session::client().cdi_importer(&i).await?;
            resultat.try_set(Some((i.apercu, r)));
            Ok(if i.apercu {
                "Aperçu prêt : rien n'a été écrit."
            } else {
                "Import terminé."
            }
            .to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-import">
            <h3 id="cdi-import" class="vs-section-titre">"Importer un catalogue"</h3>
            <ZoneTexte id="cdi-import-csv" libelle="Contenu du fichier" valeur=csv
                aide="Une ligne d'en-tête puis, par document : titre;auteur;isbn;nature;nombre;cote."/>
            {move || lieux.get().map(|l| view! {
                <Selection id="cdi-import-lieu" libelle="Rayon" valeur=lieu
                    options={std::iter::once((String::new(), "Choisir…".to_string())).chain(l).collect::<Vec<_>>()}/>
            })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lancer(true))>"Aperçu"</Bouton>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer.set(true))>"Importer"</Bouton>
            <Confirmation ouvert=confirmer id="cdi-import-confirmer" titre="Importer ce catalogue ?"
                message="Les documents et leurs exemplaires seront créés. L'aperçu montre d'abord ce qui sera écarté."
                libelle_confirmer="Importer" on_confirmer=Callback::new(move |_| lancer(false))/>
            {move || resultat.get().map(|(apercu, r)| view! {
                <p>{format!("{} : {} document(s), {} exemplaire(s), {} ligne(s) écartée(s).", if apercu { "Aperçu" } else { "Importé" }, r.notices, r.exemplaires, r.erreurs.len())}</p>
                <ul>{r.erreurs.into_iter().take(50).map(|e| view! { <li>{e}</li> }).collect_view()}</ul>
            })}
        </section>
    }
}

/// Le fichier choisi, lu en octets (un export UNIMARC n'est pas forcément en UTF-8).
#[cfg(target_arch = "wasm32")]
async fn octets_choisis(input: &web_sys::HtmlInputElement) -> Result<Option<Vec<u8>>, String> {
    let Some(f) = input.files().and_then(|l| l.get(0)) else {
        return Ok(None);
    };
    if f.size() > 5.0 * 1024.0 * 1024.0 {
        return Err("Ce fichier dépasse 5 Mo : découpez-le.".into());
    }
    let tampon = wasm_bindgen_futures::JsFuture::from(f.array_buffer())
        .await
        .map_err(|_| "Ce fichier n'a pas pu être lu.".to_string())?;
    Ok(Some(web_sys::js_sys::Uint8Array::new(&tampon).to_vec()))
}

#[cfg(not(target_arch = "wasm32"))]
async fn octets_choisis(_input: &web_sys::HtmlInputElement) -> Result<Option<Vec<u8>>, String> {
    Ok(None)
}

/// Les derniers imports, pour en annuler un : ce qui a déjà servi est gardé.
#[component]
fn LotsImport(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let lots = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .cdi_lots_import()
                .await
                .unwrap_or_default()
        }
    });
    view! {
        {move || lots.get().filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-labelledby="cdi-lots">
                <h3 id="cdi-lots" class="vs-section-titre">"Derniers imports"</h3>
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|x| {
                        let id = x.id;
                        let texte = format!("{} du {} : {} document(s), {} exemplaire(s)",
                            if x.format == "csv" { "CSV" } else { "Autre logiciel" },
                            date_longue(x.cree_le.date_naive()), x.notices, x.exemplaires);
                        let confirmer = RwSignal::new(false);
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}{x.annule_le.map(|_| " · annulé")}</span>
                                {x.annule_le.is_none().then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| confirmer.set(true))>"Annuler cet import"</Bouton>
                                    <Confirmation ouvert=confirmer id=format!("cdi-lot-{id}") titre="Annuler cet import ?"
                                        message="Les exemplaires jamais prêtés sortent de l'inventaire et leurs notices sont retirées."
                                        libelle_confirmer="Annuler l'import"
                                        on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                            let r = session::client().cdi_annuler_lot_import(id).await?;
                                            Ok(format!("{} exemplaire(s) retiré(s), {} notice(s) retirée(s), {} gardé(s).",
                                                r.exemplaires_retires, r.notices_retirees, r.conserves))
                                        }))/>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn ImportUnimarc(ecriture: Ecriture) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let lieu = RwSignal::new(String::new());
    let lieux = localisations();
    let resultat = RwSignal::new(None::<(bool, ResultatImportCdi)>);
    let confirmer = RwSignal::new(false);
    let lancer = move |apercu: bool| {
        let Ok(localisation_id) = lieu.get_untracked().parse::<Uuid>() else {
            ecriture
                .erreur
                .set(Some("Choisissez le rayon des exemplaires.".into()));
            return;
        };
        let Some(input) = champ.get_untracked() else {
            return;
        };
        if ecriture.en_cours.get_untracked() {
            return;
        }
        ecriture.erreur.set(None);
        ecriture.en_cours.set(true);
        leptos::task::spawn_local(async move {
            let lu = octets_choisis(&input).await;
            ecriture.en_cours.try_set(false);
            match lu {
                Err(m) => {
                    ecriture.erreur.try_set(Some(m));
                }
                Ok(None) => {
                    ecriture
                        .erreur
                        .try_set(Some("Choisissez le fichier UNIMARC.".into()));
                }
                Ok(Some(octets)) => {
                    let i = ImportUnimarcCdi {
                        fichier_base64: base64::engine::general_purpose::STANDARD.encode(octets),
                        localisation_id,
                        apercu,
                    };
                    ecriture.lancer(async move {
                        let r = session::client().cdi_importer_unimarc(&i).await?;
                        resultat.try_set(Some((i.apercu, r)));
                        Ok(if i.apercu {
                            "Aperçu prêt : rien n'a été écrit."
                        } else {
                            "Import terminé."
                        }
                        .to_string())
                    });
                }
            }
        });
    };
    view! {
        <section aria-labelledby="cdi-unimarc">
            <h3 id="cdi-unimarc" class="vs-section-titre">"Importer depuis un autre logiciel (UNIMARC ou MARC21)"</h3>
            <p>"Export ISO 2709 de votre logiciel de CDI : notices et exemplaires. Aucun prêt ni lecteur n'est repris."</p>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="cdi-unimarc-fichier">"Fichier d'export (5 Mo au plus)"</label>
                <input id="cdi-unimarc-fichier" class="ui-champ__controle" type="file" accept=".iso,.mrc,.uni,.pan,.txt" node_ref=champ
                    on:change=move |_| resultat.set(None)/>
            </div>
            {move || lieux.get().map(|l| view! {
                <Selection id="cdi-unimarc-lieu" libelle="Rayon" valeur=lieu
                    options={std::iter::once((String::new(), "Choisir…".to_string())).chain(l).collect::<Vec<_>>()}/>
            })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lancer(true))>"Aperçu"</Bouton>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer.set(true))>"Importer"</Bouton>
            <Confirmation ouvert=confirmer id="cdi-unimarc-confirmer" titre="Importer ce fichier ?"
                message="Les documents et leurs exemplaires seront créés. L'aperçu montre d'abord ce qui sera écarté."
                libelle_confirmer="Importer" on_confirmer=Callback::new(move |_| lancer(false))/>
            {move || resultat.get().map(|(apercu, r)| view! {
                <p>{format!("{} : {} document(s), {} exemplaire(s), {} signalement(s).", if apercu { "Aperçu" } else { "Importé" }, r.notices, r.exemplaires, r.erreurs.len())}</p>
                <ul>{r.erreurs.into_iter().take(50).map(|e| view! { <li>{e}</li> }).collect_view()}</ul>
            })}
        </section>
    }
}
