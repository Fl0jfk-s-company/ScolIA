//! Socle 9 : `/web/imports/eleves` (tableur des élèves) et `/web/exports/officiels` (exports, contrôle, registre).
//!
//! Aucune règle métier ici. Les exports destinés aux applications nationales sont des **fichiers de travail non
//! homologués** : l'écran le dit sur chacun.

use base64::Engine;
use ent_types::echanges_ecrans::{
    AnnulationImportDto, DeciderEcartBody, EcartImportDto, ExportTraceDto, ImportAgendaBody,
    LotImportResumeDto, PreControleExportDto, RapportImportAgendaDto, RetourBanqueDto,
};
use ent_types::inscriptions::{ImportBody, LotImportDto, TraiterLigneBody};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;

use crate::noyau::coquille::use_droits_moteur;
use leptos_meta::Title;

use crate::modules::import_siecle::{octets_choisis, statut_ligne};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

pub const COLONNES_CSV: &str = "nom;prenom;date_naissance;sexe;ine;classe;regime;resp1_nom;resp1_prenom;resp1_email;resp1_telephone;resp1_legal";

/// Lit le fichier choisi comme du texte UTF-8 (les tableurs savent l'enregistrer ainsi).
pub fn texte_csv(octets: Vec<u8>) -> Result<String, String> {
    String::from_utf8(octets).map_err(|_| {
        "Ce fichier n'est pas en UTF-8. Dans le tableur, enregistrez-le en « CSV UTF-8 », puis redéposez-le.".to_string()
    })
}

pub fn statut_lot(statut: &str) -> (&'static str, TonEtat) {
    match statut {
        "previsualise" => ("À valider", TonEtat::Avertissement),
        "applique" => ("Appliqué", TonEtat::Ok),
        "annule" => ("Abandonné", TonEtat::Neutre),
        _ => ("Autre", TonEtat::Neutre),
    }
}

pub fn libelle_export(type_export: &str) -> &'static str {
    match type_export {
        "lsl" => "Livret scolaire du lycée (fichier de travail)",
        "lsun" => "Livret scolaire unique (fichier de travail)",
        "notanet" => "Brevet (fichier de travail)",
        "parcoursup" => "Parcoursup (fichier de travail)",
        "onde" => "ONDE (fichier de travail)",
        "oneroster" => "Annuaire OneRoster",
        "sds" => "Annuaire Microsoft School Data Sync",
        "apple" => "Annuaire Apple School Manager",
        "reversibilite" => "Paquet de réversibilité",
        "dossier" => "Export du dossier d'un élève",
        _ => "Export",
    }
}

#[component]
fn Personnel(children: ChildrenFn) -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => children().into_any(),
        }}
    }
}

// ----------------------------------------------------------------------------------- imports

#[component]
pub fn PageImportEleves() -> impl IntoView {
    view! {
        <Title text="Importer des élèves"/>
        <EnTetePage
            surtitre="Démarrage de l'établissement".to_string()
            titre="Importer des élèves depuis un tableur".to_string()
            sous_titre="Rien n'est enregistré avant votre validation : vous voyez d'abord ce qui sera créé, ce qui existe déjà et ce qui est rejeté.".to_string()
        />
        <p><a href=crate::modules::echanges_suivi::ADRESSE_SUIVI_ECHANGES>"Suivi des échanges : alertes, comparaisons, disparus"</a></p>
        <Personnel><ImportCsv/><crate::modules::import_eleves::Depot/></Personnel>
    }
}

#[component]
fn ImportCsv() -> impl IntoView {
    let lot = RwSignal::new(None::<LotImportDto>);
    let historique = LocalResource::new(|| async { session::client().imports_historique().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| historique.refetch()));
    let champ = NodeRef::<leptos::html::Input>::new();
    let tous_legaux = RwSignal::new(false);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(c) = champ.get_untracked() else {
            return;
        };
        let tous = tous_legaux.get_untracked();
        lot.set(None);
        ecriture.lancer(async move {
            let (nom, octets) = octets_choisis(&c)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?
                .ok_or_else(|| {
                    ent_web_api::ApiError::Invalide("Choisissez un fichier CSV.".into())
                })?;
            let contenu = texte_csv(octets).map_err(ent_web_api::ApiError::Invalide)?;
            let l = session::client()
                .previsualiser_import(&ImportBody {
                    nom_fichier: nom,
                    contenu,
                    tous_responsables_legaux: tous,
                })
                .await?;
            lot.set(Some(l));
            Ok("Fichier lu : vérifiez l'aperçu.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="imp-depot">
            <h2 id="imp-depot" class="vs-section-titre">"Déposer un fichier"</h2>
            <p>"CSV séparé par des points-virgules, avec une ligne d'en-tête, 2 Mo au plus. Colonnes reconnues : "<code>{COLONNES_CSV}</code>"."</p>
            <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="imp-fichier">"Fichier des élèves"</label>
                    <input id="imp-fichier" class="ui-champ__controle" type="file" accept=".csv,text/csv" node_ref=champ/>
                </div>
                <label>
                    <input type="checkbox" on:change=move |ev| tous_legaux.set(event_target_checked(&ev))/>
                    " Sans colonne « responsable légal » : considérer tous les responsables comme légaux (autorité parentale et droits)."
                </label>
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Lire le fichier"</Bouton></div>
            </form>
        </section>
        {move || lot.get().map(|l| view! { <ApercuCsv l=l lot=lot ecriture=ecriture/> })}
        <Correspondances ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="imp-histo">
            <h2 id="imp-histo" class="vs-section-titre">"Fichiers déjà déposés"</h2>
            {move || match historique.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| historique.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun fichier déposé.".to_string()/> }.into_any(),
                Some(Ok(l)) => view! { <Historique lots=l lot=lot ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ApercuCsv(
    l: LotImportDto,
    lot: RwSignal<Option<LotImportDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = l.id;
    let ouvert = l.statut == "previsualise";
    let a_faire = l.nb_a_creer > 0 || l.nb_changements_classe > 0;
    let rejets: Vec<_> = l
        .lignes
        .iter()
        .filter(|x| x.statut == "rejet")
        .take(100)
        .cloned()
        .collect();
    let autres_rejets = (l.nb_rejets as usize).saturating_sub(rejets.len());
    let relire = move || async move {
        let l = session::client().lot_import(id).await?;
        lot.set(Some(l));
        Ok::<_, ent_web_api::ApiError>(())
    };
    view! {
        <section class="fgc-section" aria-labelledby="imp-apercu">
            <h2 id="imp-apercu" class="vs-section-titre">{format!("Aperçu de {}", l.nom_fichier)}</h2>
            <p>{format!("{} ligne(s) : {} à créer, {} déjà présente(s), {} rejetée(s), {} changement(s) de classe, {} créée(s).",
                l.nb_lignes, l.nb_a_creer, l.nb_existantes, l.nb_rejets, l.nb_changements_classe, l.nb_creees)}</p>
            {l.avertissements.iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a.clone()/> }).collect_view()}
            {(!rejets.is_empty()).then(|| view! {
                <h3>"Lignes rejetées"</h3>
                <p>"Corrigez le tableur et redéposez-le, ou écartez la ligne."</p>
                <ul>
                    {rejets.into_iter().map(|r| {
                        let ligne = r.id;
                        let (libelle, ton) = statut_ligne(&r.statut);
                        view! {
                            <li>
                                <Badge ton=ton libelle=libelle/>
                                {format!(" Ligne {} : {} {}. {}", r.numero, r.eleve_nom, r.eleve_prenom, r.motifs.join(" ; "))}
                                " "
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let relire = relire;
                                    ecriture.lancer(async move {
                                        session::client().traiter_ligne_import(ligne, &TraiterLigneBody { action: "ignorer".into(), corrections: Default::default() }).await?;
                                        relire().await?;
                                        Ok("Ligne écartée.".to_string())
                                    })
                                })>{format!("Écarter la ligne {}", r.numero)}</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {(autres_rejets > 0).then(|| view! { <p>{format!("Et {autres_rejets} autre(s) ligne(s) rejetée(s).")}</p> })}
            })}
            {(l.nb_existantes > 0 && ouvert).then(|| view! { <Rapprochements lot=id apercu=lot ecriture=ecriture/> })}
            {(l.nb_existantes > 0).then(|| view! { <Ecarts lot=id ecriture=ecriture/> })}
            {ouvert.then(|| view! { <GardeFou lot=id ecriture=ecriture/> })}
            {ouvert.then(|| view! {
                <div class="fgc-actions">
                    {a_faire.then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                            let l = session::client().appliquer_import(id).await?;
                            let message = format!("Import appliqué : {} élève(s) créé(s).", l.nb_creees);
                            lot.set(Some(l));
                            Ok(message)
                        }))>"Valider et créer"</Bouton>
                    })}
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().annuler_import(id).await?;
                        lot.set(None);
                        Ok("Lot abandonné : rien n'a été enregistré.".to_string())
                    }))>"Abandonner ce lot"</Bouton>
                </div>
                <p class="texte-attenue">"Après validation, le lot peut encore être défait depuis la liste des fichiers : les fiches qui ont servi sont gardées."</p>
            })}
        </section>
    }
}

pub fn libelle_ecart(classe: &str) -> &'static str {
    match classe {
        "source_modifiee" => "Le fichier a changé depuis la dernière fois",
        "correction_locale" => "Corrigé dans ScolIA, le fichier n'a pas suivi",
        "conflit" => "Le fichier et la fiche ont changé tous les deux",
        "nouveau" => "Absent de la fiche",
        _ => "Différent de la fiche",
    }
}

/// X2a : les élèves reconnus par leur seul nom et date de naissance.
#[component]
fn Rapprochements(
    lot: uuid::Uuid,
    apercu: RwSignal<Option<LotImportDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().import_rapprochements(lot).await },
        );
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <h3>"Même élève ?"</h3>
            <p>"Ces lignes sans INE ont été rapprochées par le nom et la date de naissance. Votre réponse est mémorisée."</p>
            <ul>
                {l.into_iter().map(|r| {
                    let ligne = r.ligne_id;
                    let repondre = move |meme: bool| Callback::new(move |_| ecriture.lancer(async move {
                        session::client().rapprocher_ligne_import(ligne, meme).await?;
                        apercu.set(Some(session::client().lot_import(lot).await?));
                        Ok("Réponse mémorisée.".to_string())
                    }));
                    view! {
                        <li>
                            {format!("Ligne {} : {} et la fiche ", r.numero, r.ligne)}
                            <a href=format!("/web/eleves/{}", r.eleve_id)>{r.eleve.clone()}</a>" "
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=repondre(true)>"Même élève"</Bouton>
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=repondre(false)>"Autre élève : créer"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        })}
    }
}

/// X2c : la direction lève, avec un motif, le blocage d'un fichier au volume anormal.
#[component]
fn GardeFou(lot: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let droits = use_droits();
    let motif = RwSignal::new(String::new());
    view! {
        {move || droits.get().gerer_securite.then(|| view! {
            <details>
                <summary>"Le garde-fou a bloqué ce fichier ?"</summary>
                <p>"Un fichier qui changerait ou ferait disparaître plus que le seuil réglé (un sur cinq par défaut) est bloqué. Levez le blocage seulement après avoir vérifié qu'il s'agit du bon fichier (passkey de moins de 15 minutes)."</p>
                <ChampTexte id="garde-motif" libelle="Motif" valeur=motif/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().lever_garde_fou(lot, &motif.get_untracked()).await?;
                    Ok("Blocage levé : vous pouvez valider le lot.".to_string())
                }))>"Lever le blocage"</Bouton>
            </details>
        })}
    }
}

/// X2a : les réponses mémorisées, et comment les défaire.
#[component]
fn Correspondances(ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().import_correspondances().await });
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="fgc-section" aria-labelledby="imp-corr">
                <h2 id="imp-corr" class="vs-section-titre">"Rapprochements mémorisés"</h2>
                <ul>
                    {l.into_iter().map(|c| {
                        let id = c.id;
                        view! {
                            <li>
                                {format!("{} : {} ({}) ", c.eleve, if c.meme { "même élève confirmé" } else { "à ne pas confondre" }, c.le.format("%d/%m/%Y"))}
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().oublier_correspondance(id).await?;
                                    liste.refetch();
                                    Ok("Oublié : la question sera reposée au prochain fichier.".to_string())
                                }))>"Oublier"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

/// X2b : ce qui diffère entre le fichier et les fiches des élèves déjà présents. Rien n'est modifié.
#[component]
fn Ecarts(lot: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().import_ecarts(lot).await });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Comparaison avec les fiches…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun écart avec les fiches existantes."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <h3>{format!("{} écart(s) avec les fiches existantes", l.len())}</h3>
                <p>"Rien ne change sans votre choix : reprenez la valeur du fichier (la correction d'identité est tracée) ou gardez ScolIA, et la même valeur ne vous sera plus proposée."</p>
                <ul>
                    {l.into_iter().map(|e: EcartImportDto| {
                        let (eleve_id, champ) = (e.eleve_id, e.champ.clone());
                        let decider = move |reprendre: bool| {
                            let champ = champ.clone();
                            Callback::new(move |_| {
                                let b = DeciderEcartBody { eleve_id, champ: champ.clone(), reprendre };
                                ecriture.lancer(async move {
                                    session::client().decider_import_ecart(lot, &b).await?;
                                    liste.refetch();
                                    Ok(if b.reprendre { "Valeur du fichier reprise.".to_string() } else { "ScolIA gardé.".to_string() })
                                })
                            })
                        };
                        view! {
                        <li>
                            <a href=format!("/web/eleves/{}", e.eleve_id)>{e.eleve}</a>
                            {format!(", {} : fichier « {} », fiche « {} ». {}.", e.champ.replace('_', " "), e.valeur_fichier, e.valeur_scolia, libelle_ecart(&e.classe))}
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=decider(true)>"Reprendre le fichier"</Bouton>
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=decider(false)>"Garder ScolIA"</Bouton>
                        </li>
                        }
                    }).collect_view()}
                </ul>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                        let n = session::client().noter_import_ecarts(lot).await?;
                        liste.refetch();
                        Ok(format!("{n} écart(s) notés comme vus."))
                    }))>"Noter comme vus"</Bouton>
                </div>
            }.into_any(),
        }}
    }
}

#[component]
fn Historique(
    lots: Vec<LotImportResumeDto>,
    lot: RwSignal<Option<LotImportDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    // Défaire retire des fiches : deux gestes, et le bilan reste affiché.
    let a_confirmer = RwSignal::new(None::<uuid::Uuid>);
    let bilan = RwSignal::new(None::<AnnulationImportDto>);
    view! {
        {move || bilan.get().map(|b| view! {
            <p role="status">{format!("{} fiche(s) retirée(s), {} gardée(s).", b.annules, b.gardes.len())}</p>
            {(!b.gardes.is_empty()).then(|| view! { <p>{format!("Gardées parce qu'elles ont servi depuis l'import : {}.", b.gardes.join(", "))}</p> })}
        })}
        <ul>
            {lots.into_iter().map(|h| {
                let (libelle, ton) = statut_lot(&h.statut);
                let id = h.id;
                // Seuls les lots du tableur se reprennent ici ; les lots SIECLE gardent leur propre écran.
                let ouvrable = h.statut == "previsualise" && h.format.starts_with("scolia_eleves");
                let defaisable = h.statut == "applique" && h.format.starts_with("scolia_eleves");
                view! {
                    <li>
                        <Badge ton=ton libelle=libelle/>
                        {format!(" {} du {} : {} ligne(s), {} créée(s), {} rejetée(s). ",
                            h.nom_fichier, h.cree_le.format("%d/%m/%Y"), h.nb_lignes, h.nb_creees, h.nb_rejets)}
                        {ouvrable.then(|| view! {
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let l = session::client().lot_import(id).await?;
                                lot.set(Some(l));
                                Ok("Lot rouvert.".to_string())
                            }))>"Reprendre"</Bouton>
                        })}
                        {defaisable.then(|| view! {
                            {move || if a_confirmer.get() == Some(id) {
                                view! {
                                    <span>"Retirer les élèves créés par ce fichier qui n'ont pas servi depuis ? "</span>
                                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        let b = session::client().defaire_import(id).await?;
                                        bilan.set(Some(b));
                                        lot.set(None);
                                        Ok("Import défait.".to_string())
                                    }))>"Confirmer le retrait"</Bouton>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| a_confirmer.set(None))>"Ne rien retirer"</Bouton>
                                }.into_any()
                            } else {
                                view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| a_confirmer.set(Some(id)))>"Défaire cet import"</Bouton>
                                }.into_any()
                            }}
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

// ----------------------------------------------------------------------------------- agenda (.ics)

pub fn etat_evenement(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "a_ajouter" => ("À ajouter", TonEtat::Info),
        "ajoute" => ("Ajouté", TonEtat::Ok),
        "deja_la" => ("Déjà dans l'agenda", TonEtat::Neutre),
        "repete" => ("Répété : à saisir comme série", TonEtat::Avertissement),
        _ => ("Illisible", TonEtat::Mal),
    }
}

#[component]
pub fn PageImportAgenda() -> impl IntoView {
    view! {
        <Title text="Importer un agenda"/>
        <EnTetePage
            surtitre="Échanges avec l'extérieur".to_string()
            titre="Importer un agenda (.ics)".to_string()
            sous_titre="Vous voyez d'abord la liste. Ce qui est repris arrive en brouillon, visible de vous seul jusqu'à publication.".to_string()
        />
        <Personnel><ImportAgenda/></Personnel>
    }
}

#[component]
fn ImportAgenda() -> impl IntoView {
    let rapport = RwSignal::new(None::<RapportImportAgendaDto>);
    let contenu = RwSignal::new(String::new());
    let type_code = RwSignal::new("evenement".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let champ = NodeRef::<leptos::html::Input>::new();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(c) = champ.get_untracked() else {
            return;
        };
        rapport.set(None);
        ecriture.lancer(async move {
            let (_, octets) = octets_choisis(&c)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?
                .ok_or_else(|| {
                    ent_web_api::ApiError::Invalide("Choisissez un fichier .ics.".into())
                })?;
            let texte = String::from_utf8_lossy(&octets).into_owned();
            let r = session::client()
                .importer_agenda(&ImportAgendaBody {
                    texte: texte.clone(),
                    type_code: type_code.get_untracked(),
                    apercu: true,
                })
                .await?;
            contenu.set(texte);
            rapport.set(Some(r));
            Ok("Fichier lu : vérifiez la liste.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="ics-type">"Type donné à ces événements"</label>
                <select id="ics-type" class="ui-champ__controle" on:change=move |ev| type_code.set(event_target_value(&ev))>
                    {ent_types::agenda::TYPES_INTEGRES.iter().filter(|t| t.0 != "feuille_semaine")
                        .map(|(code, nom, _)| view! { <option value=*code selected=*code == "evenement">{*nom}</option> }).collect_view()}
                </select>
            </div>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="ics-fichier">"Fichier .ics (500 événements au plus)"</label>
                <input id="ics-fichier" class="ui-champ__controle" type="file" accept=".ics,text/calendar" node_ref=champ/>
            </div>
            <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Lire le fichier"</Bouton></div>
        </form>
        {move || rapport.get().map(|r| {
            let a_faire = !r.ecrit && r.lignes.iter().any(|l| l.etat == "a_ajouter");
            view! {
                <section class="fgc-section" aria-labelledby="ics-liste">
                    <h2 id="ics-liste" class="vs-section-titre">{format!("{} événement(s) lu(s), {} ajouté(s)", r.lignes.len(), r.ajoutes)}</h2>
                    <ul>
                        {r.lignes.into_iter().map(|l| {
                            let (libelle, ton) = etat_evenement(&l.etat);
                            view! { <li><Badge ton=ton libelle=libelle/>{format!(" {} : {}", l.jour.format("%d/%m/%Y"), l.titre)}</li> }
                        }).collect_view()}
                    </ul>
                    {a_faire.then(|| view! {
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let r = session::client()
                                    .importer_agenda(&ImportAgendaBody { texte: contenu.get_untracked(), type_code: type_code.get_untracked(), apercu: false })
                                    .await?;
                                let message = format!("{} événement(s) ajouté(s) en brouillon.", r.ajoutes);
                                rapport.set(Some(r));
                                Ok(message)
                            }))>"Ajouter à l'agenda"</Bouton>
                        </div>
                    })}
                </section>
            }
        })}
    }
}

// ----------------------------------------------------------------------------------- retours de la banque

/// Dépôt du compte rendu de la banque (pain.002) : les refus deviennent des rejets de prélèvement.
#[component]
pub fn RetourBanque() -> impl IntoView {
    let bilan = RwSignal::new(None::<RetourBanqueDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let champ = NodeRef::<leptos::html::Input>::new();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(c) = champ.get_untracked() else {
            return;
        };
        bilan.set(None);
        ecriture.lancer(async move {
            let (_, octets) = octets_choisis(&c)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?
                .ok_or_else(|| {
                    ent_web_api::ApiError::Invalide("Choisissez le fichier de la banque.".into())
                })?;
            let r = session::client()
                .traiter_retour_banque(String::from_utf8_lossy(&octets).into_owned())
                .await?;
            let message = format!("{} rejet(s) enregistré(s).", r.enregistres);
            bilan.set(Some(r));
            Ok(message)
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="banque-retour">
            <h2 id="banque-retour" class="vs-section-titre">"Compte rendu de la banque"</h2>
            <p>"Déposez le fichier XML « pain.002 » envoyé par la banque : chaque prélèvement refusé est enregistré comme un rejet."</p>
            <RetourEcriture ecriture=ecriture/>
            <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="banque-fichier">"Fichier de la banque"</label>
                    <input id="banque-fichier" class="ui-champ__controle" type="file" accept=".xml,text/xml" node_ref=champ/>
                </div>
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Lire le compte rendu"</Bouton></div>
            </form>
            {move || bilan.get().map(|b| view! {
                <p role="status">{format!("{} rejet(s) enregistré(s), {} opération(s) acceptée(s) ou en attente.", b.enregistres, b.acceptes)}</p>
                {(!b.a_voir.is_empty()).then(|| view! {
                    <h3>"À voir à la main"</h3>
                    <ul>{b.a_voir.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                })}
            })}
        </section>
    }
}

// ----------------------------------------------------------------------------------- exports

#[component]
pub fn PageExportsOfficiels() -> impl IntoView {
    view! {
        <Title text="Exports officiels"/>
        <EnTetePage
            surtitre="Échanges avec l'extérieur".to_string()
            titre="Exports officiels".to_string()
            sous_titre="Contrôlez les données, produisez les fichiers, gardez la trace de ce qui est sorti.".to_string()
        />
        <Personnel><Exports/></Personnel>
    }
}

#[component]
fn Exports() -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let periode = RwSignal::new(String::new());
    let annee = RwSignal::new(String::new());
    let controle = LocalResource::new(move || {
        let c = classe.get();
        async move { session::client().exports_precontrole(&c).await }
    });
    let periodes = LocalResource::new(|| async { session::client().periodes_notes().await });
    let registre = LocalResource::new(|| async { session::client().exports_registre().await });
    // La liste des classes reste affichée pendant qu'on recalcule le contrôle.
    let classes = RwSignal::new(Vec::<String>::new());
    Effect::new(move |_| {
        if let Some(Ok(c)) = controle.get() {
            classes.set(c.classes.clone());
        }
    });
    view! {
        <Alerte niveau=Niveau::Avertissement titre="Fichiers de travail, non homologués : ils servent à préparer et vérifier la saisie dans les applications nationales, pas à les y déposer tels quels.".to_string()/>
        <section class="fgc-section" aria-labelledby="exp-choix">
            <h2 id="exp-choix" class="vs-section-titre">"Périmètre"</h2>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="exp-classe">"Classe"</label>
                <select id="exp-classe" class="ui-champ__controle" on:change=move |ev| classe.set(event_target_value(&ev))>
                    <option value="">"Tout l'établissement"</option>
                    {move || classes.get().into_iter().map(|c| view! { <option value=c.clone() selected=classe.get_untracked() == c>{c.clone()}</option> }).collect_view()}
                </select>
            </div>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="exp-periode">"Période (livrets et brevet)"</label>
                <select id="exp-periode" class="ui-champ__controle" on:change=move |ev| periode.set(event_target_value(&ev))>
                    <option value="">"Choisir"</option>
                    {move || periodes.get().and_then(Result::ok).unwrap_or_default().into_iter()
                        .map(|p| view! { <option value=p.id.to_string()>{p.libelle}</option> }).collect_view()}
                </select>
            </div>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="exp-annee">"Année scolaire (Parcoursup)"</label>
                <input id="exp-annee" class="ui-champ__controle" placeholder="2026-2027" on:input=move |ev| annee.set(event_target_value(&ev).trim().to_string())/>
            </div>
        </section>
        <section class="fgc-section" aria-labelledby="exp-controle">
            <h2 id="exp-controle" class="vs-section-titre">"Contrôle avant export"</h2>
            {move || match controle.get() {
                None => view! { <Squelette lignes=3 libelle="Contrôle en cours…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| controle.refetch())/> }.into_any(),
                Some(Ok(c)) => view! { <Controle c=c/> }.into_any(),
            }}
        </section>
        <section class="fgc-section" aria-labelledby="exp-fichiers">
            <h2 id="exp-fichiers" class="vs-section-titre">"Fichiers"</h2>
            <ul>
                {move || {
                    let (c, p) = (classe.get(), periode.get().parse::<uuid::Uuid>().ok());
                    [("lsl", "Livret scolaire du lycée"), ("lsun", "Livret scolaire unique"), ("notanet", "Brevet")]
                        .map(|(quoi, nom)| match p.filter(|_| !c.is_empty()) {
                            Some(p) => view! { <li><a href=ent_web_api::lien_export_periode(quoi, &c, p) rel="external">{format!("{nom}, classe {c} (CSV)")}</a></li> }.into_any(),
                            None => view! { <li class="texte-attenue">{format!("{nom} : choisissez une classe et une période.")}</li> }.into_any(),
                        }).collect_view()
                }}
                {move || {
                    let (c, a) = (classe.get(), annee.get());
                    if c.is_empty() || a.is_empty() {
                        view! { <li class="texte-attenue">"Parcoursup : choisissez une classe et indiquez l'année scolaire."</li> }.into_any()
                    } else {
                        view! { <li><a href=ent_web_api::lien_export_parcoursup(&c, &a) rel="external">{format!("Parcoursup, classe {c} (CSV)")}</a></li> }.into_any()
                    }
                }}
                <li><a href=move || ent_web_api::lien_export_onde(&classe.get()) rel="external">"ONDE (CSV)"</a></li>
            </ul>
        </section>
        <section class="fgc-section" aria-labelledby="exp-annuaire">
            <h2 id="exp-annuaire" class="vs-section-titre">"Annuaire pour Google, Microsoft ou Apple"</h2>
            <p>"Archive OneRoster 1.1 : élèves présents, enseignants et classes de l'année. Aucun responsable, aucun élève protégé. Format expérimental, à essayer d'abord sur un environnement de test."</p>
            <p><a href=ent_web_api::lien_export_oneroster() rel="external">"Télécharger l'annuaire OneRoster (ZIP, accepté par Apple School Manager)"</a></p>
            <p><a href=ent_web_api::lien_export_sds() rel="external">"Télécharger l'annuaire Microsoft School Data Sync v2.1 (ZIP)"</a></p>
            <p><a href=ent_web_api::lien_export_apple() rel="external">"Télécharger les modèles CSV d'Apple School Manager (ZIP)"</a></p>
        </section>
        <p><a href=crate::modules::echanges_suivi::ADRESSE_SUIVI_ECHANGES>"Effectifs datés, registre des élèves et dossier de transfert"</a></p>
        <Reversibilite/>
        <FluxDeDonnees/>
        <section class="fgc-section" aria-labelledby="exp-registre">
            <h2 id="exp-registre" class="vs-section-titre">"Exports déjà produits"</h2>
            <p><Bouton variante=Variante::Discret on_click=Callback::new(move |_| registre.refetch())>"Actualiser la liste"</Bouton></p>
            {move || match registre.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun export pour l'instant.".to_string()/> }.into_any(),
                Some(Ok(l)) => view! { <Registre lignes=l/> }.into_any(),
            }}
        </section>
    }
}

/// X19 : ce qui entre et ce qui sort, en clair. La même liste, commentée, est dans `docs/conformite/FLUX_DE_DONNEES.md`.
pub const FLUX: &[(&str, &str, &str)] = &[
    (
        "Entrée",
        "Élèves et responsables (tableur, SIECLE)",
        "fichier déposé par l'établissement",
    ),
    (
        "Entrée",
        "Structure et personnels (STS-web)",
        "fichier déposé par l'établissement",
    ),
    (
        "Entrée",
        "Calendrier scolaire et agenda (.ics)",
        "fichier déposé par l'établissement",
    ),
    (
        "Entrée",
        "Comptes rendus de la banque (pain.002)",
        "fichier déposé par la comptabilité",
    ),
    (
        "Sortie",
        "Livrets, brevet, Parcoursup, ONDE",
        "fichier de travail téléchargé, non homologué",
    ),
    (
        "Sortie",
        "Annuaire OneRoster et Microsoft SDS",
        "archive téléchargée par un compte habilité",
    ),
    (
        "Sortie",
        "Prélèvements et virements (SEPA)",
        "fichier remis à la banque par la comptabilité",
    ),
];

/// La sortie des données métier, pour les reprendre ailleurs : direction seulement.
#[component]
fn Reversibilite() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    // Montré une seule fois : le serveur ne le garde pas.
    let mot_de_passe = RwSignal::new(None::<String>);
    view! {
        {move || moteur.get().a_etablissement("echanges.reversibilite").then(|| view! {
            <section class="fgc-section" aria-labelledby="exp-reversibilite">
                <h2 id="exp-reversibilite" class="vs-section-titre">"Reprendre vos données (réversibilité)"</h2>
                <p>"Un fichier ZIP chiffré par partie, en format ouvert. Santé, suivi psychologique et social, messagerie, votes, paie, comptes de connexion et fichiers joints n'y sont pas. Les adresses protégées, les interdictions et les mesures de confidentialité non plus : reportez-les à la main dans le nouvel outil avant de l'ouvrir aux familles. Ces fichiers contiennent des données personnelles : gardez-les en lieu sûr."</p>
                <p>"Une connexion par passkey de moins de 15 minutes est demandée. Le mot de passe de l'archive s'affiche une seule fois ; ouvrez-la avec 7-Zip, WinRAR ou Keka."</p>
                <RetourEcriture ecriture=ecriture/>
                {move || mot_de_passe.get().map(|m| view! {
                    <p>"Mot de passe de l'archive, à noter maintenant : " <code>{m}</code></p>
                })}
                {ent_types::echanges_ecrans::PARTIES_REVERSIBILITE.iter().map(|(code, libelle)| view! {
                    <p><Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        mot_de_passe.set(None);
                        ecriture.lancer(async move {
                            let p = session::client().exporter_reversibilite(code).await?;
                            let octets = base64::engine::general_purpose::STANDARD
                                .decode(&p.contenu_base64)
                                .map_err(|e| ApiError::Decodage(e.to_string()))?;
                            enregistrer_telechargement(&format!("reversibilite-{code}.zip"), "application/zip", &octets)
                                .map_err(ApiError::Invalide)?;
                            mot_de_passe.set(Some(p.mot_de_passe));
                            Ok("Archive téléchargée.".to_string())
                        })
                    })>{format!("Télécharger : {libelle}")}</Bouton></p>
                }).collect_view()}
            </section>
        })}
    }
}

/// ITP-131 : « à qui mes données ont été transmises », pour les familles et les élèves majeurs.
#[component]
pub fn MesTransmissions() -> impl IntoView {
    let l = LocalResource::new(|| async {
        session::client()
            .mes_transmissions()
            .await
            .unwrap_or_default()
    });
    view! {
        {move || l.get().filter(|l| !l.is_empty()).map(|l| view! {
            <section class="securite__bloc" aria-labelledby="mes-transmissions">
                <h2 id="mes-transmissions" class="securite__titre">"Exports qui contiennent ces données"</h2>
                <ul>
                    {l.into_iter().map(|t| view! {
                        <li>{format!("{} : {}, {}.", t.le.format("%d/%m/%Y"), libelle_export(&t.type_export), t.personne)}</li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn FluxDeDonnees() -> impl IntoView {
    view! {
        <section class="fgc-section" aria-labelledby="exp-flux">
            <h2 id="exp-flux" class="vs-section-titre">"Flux de données avec l'extérieur"</h2>
            <p>"Aucun de ces flux ne part tout seul : chacun demande un geste d'une personne habilitée."</p>
            <table class="ui-table">
                <caption class="ui-sr">"Flux de données entrants et sortants"</caption>
                <thead><tr><th scope="col">"Sens"</th><th scope="col">"Données"</th><th scope="col">"Comment"</th></tr></thead>
                <tbody>
                    {FLUX.iter().map(|(sens, quoi, comment)| view! { <tr><td>{*sens}</td><th scope="row">{*quoi}</th><td>{*comment}</td></tr> }).collect_view()}
                </tbody>
            </table>
        </section>
    }
}

#[component]
fn Controle(c: PreControleExportDto) -> impl IntoView {
    let autres = (c.sans_ine.max(c.sans_date_naissance).max(c.sans_sexe) as usize > 0)
        && c.incomplets.len() == 50;
    view! {
        <p>{format!("{} élève(s) : {} sans INE, {} sans date de naissance, {} sans sexe.", c.nb_eleves, c.sans_ine, c.sans_date_naissance, c.sans_sexe)}</p>
        <ul>
            {c.incomplets.into_iter().map(|e| view! {
                <li>
                    <a href=format!("/web/eleves/{}", e.id)>{format!("{} {}", e.nom, e.prenom)}</a>
                    {format!(" ({}) : il manque {}.", e.classe.unwrap_or_else(|| "sans classe".into()), e.manques.join(", "))}
                </li>
            }).collect_view()}
        </ul>
        {autres.then(|| view! { <p class="texte-attenue">"Seuls les cinquante premiers sont listés : filtrez par classe pour voir les autres."</p> })}
    }
}

#[component]
fn Registre(lignes: Vec<ExportTraceDto>) -> impl IntoView {
    view! {
        <ul>
            {lignes.into_iter().map(|l| view! {
                <li>{format!("{} : {} ({}{}), par {}.",
                    l.le.format("%d/%m/%Y"),
                    libelle_export(&l.type_export),
                    l.perimetre,
                    l.nb_personnes.map(|n| format!(", {n} personne(s)")).unwrap_or_default(),
                    l.par.unwrap_or_else(|| "compte supprimé".into()))}</li>
            }).collect_view()}
        </ul>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seul_l_utf8_est_accepte() {
        assert_eq!(texte_csv(b"nom;prenom".to_vec()).unwrap(), "nom;prenom");
        assert!(texte_csv(vec![0x6e, 0xe9]).unwrap_err().contains("UTF-8"));
    }

    #[test]
    fn chaque_export_a_un_libelle() {
        for t in [
            "lsl",
            "lsun",
            "notanet",
            "parcoursup",
            "onde",
            "oneroster",
            "sds",
        ] {
            assert_ne!(libelle_export(t), "Export");
        }
    }
}
