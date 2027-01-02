//! Finances (socle 2, lot S2-9).
//!
//! Écrans :
//! - `/web/comptabilite` (personnel, `facturation.lire` / `facturation.gerer`) :
//!   génération annuelle, factures et avoirs (émission ★, avoir ★, règlement manuel),
//!   prélèvements SEPA (préparation avec pré-notification, fichier pain.008, exécution,
//!   rejets), relances (confirmation humaine ★), paramétrage (tarifs), export comptable ★ ;
//! - `/web/mes-factures` (`famille.rs`) : comptes des foyers dont la personne est payeuse.
//!
//! Routes d'`ent-api` : `/finances/*`. Le serveur décide de tout (droits, montants,
//! répartition entre payeurs, transitions) ; l'écran affiche et relaie.

mod detail;
mod famille;
pub mod modele;
mod periodes;
pub mod reductions;

pub use famille::PageFinancesFamille;

use ent_web_api::types_finances::{
    AjustementLotDto, ArticleBody, AvoirBody, AvoirLigneBody, ExecutionBody, ExportComptableBody,
    ExportComptableDto, ExportPrelevementsBody, FactureDetailDto, FactureResumeDto, FoyerEcarteDto,
    FoyerLotDto, GenerationBody, ModePaiementBody, ParametresFinancesBody, PreparationBody,
    ReglementBody, ReportLotBody, TarifBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, LienBouton,
    Niveau, OptionSegment, Segmente, Selection, Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    annee_valide, centimes_depuis_saisie, emettables, euros, libelle_prelevement, libelle_relance,
    libelle_statut, libelle_suite, lien_telechargement, pastille_echeance, ton_statut,
    total_selection, CODES_REJET, MOYENS,
};

fn date(s: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

#[component]
pub fn PageComptabilite() -> impl IntoView {
    let onglet = RwSignal::new("factures".to_string());
    let moteur = use_droits_moteur();
    let gestion = Signal::derive(move || moteur.get().peut_gerer_facturation());
    let exporter = Signal::derive(move || moteur.get().peut_exporter_facturation());
    // Le pilotage a son propre droit (direction, administrateur) : ne pas mener le comptable vers un refus.
    let pilote = Signal::derive(move || moteur.get().a_etablissement("facturation.pilotage"));
    view! {
        <Title text="Comptabilité"/>
        <EnTetePage titre="Comptabilité" sous_titre="Facturation des familles, prélèvements, relances et export comptable".to_string()/>
        <p><a href="/web/comptabilite/suivi">"Ce qui attend votre validation : brouillons, relances, contrôles"</a></p>
        <Show when=move || gestion.get()>
            <p>
                <LienBouton href=crate::modules::rapprochement::ADRESSE_RAPPROCHEMENT variante=Variante::Secondaire>
                    "Relevés bancaires et rapprochement"
                </LienBouton>
                " "
                <Show when=move || pilote.get()>
                    <LienBouton href=crate::modules::pilotage_paiements::ADRESSE_PILOTAGE_PAIEMENTS variante=Variante::Secondaire>
                        "Pilotage des paiements"
                    </LienBouton>
                    " "
                </Show>
                <LienBouton href=crate::modules::finances_cloture::ADRESSE_CABINET variante=Variante::Secondaire>
                    "Pièces, tiers et rapport annuel"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_balance::ADRESSE_BALANCE variante=Variante::Secondaire>
                    "Impayés par ancienneté"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_avoirs_lot::ADRESSE_AVOIRS_LOT variante=Variante::Secondaire>
                    "Avoirs en lot"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_attente::ADRESSE_ATTENTE variante=Variante::Secondaire>
                    "Lignes en attente"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_pertes::ADRESSE_PERTES variante=Variante::Secondaire>
                    "Créances en perte"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_depots::ADRESSE_DEPOTS variante=Variante::Secondaire>
                    "Factures aux organismes"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_contestations::ADRESSE_CONTESTATIONS variante=Variante::Secondaire>
                    "Questions des familles"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_remises::ADRESSE_REMISES variante=Variante::Secondaire>
                    "Remises d'ordre"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_engagements::ADRESSE_ENGAGEMENTS variante=Variante::Secondaire>
                    "Signataires des contrats"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_cohabitation::ADRESSE_COHABITATION variante=Variante::Secondaire>
                    "Cohabitation avec la comptabilité"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_consommations::ADRESSE_CONSOMMATIONS variante=Variante::Secondaire>
                    "Consommations à facturer"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::finances_sortie::ADRESSE_SOLDE_SORTIE variante=Variante::Secondaire>
                    "Solde de sortie d'un élève"
                </LienBouton>
                " "
                <LienBouton href=crate::noyau::navigation::REDUCTIONS variante=Variante::Secondaire>
                    "Réductions (fratrie, personnel)"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::surendettement::ADRESSE_SURENDETTEMENT variante=Variante::Secondaire>
                    "Surendettement"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::recours_cosignataires::ADRESSE_RECOURS variante=Variante::Secondaire>
                    "Recours contre un co-signataire"
                </LienBouton>
                " "
                <LienBouton href=crate::modules::regie_publique::ADRESSE_REGIE_PUBLIQUE variante=Variante::Secondaire>
                    "Régie et agent comptable"
                </LienBouton>
            </p>
        </Show>
        <Segmente nom="fin-onglet" legende="Rubrique" valeur=onglet options=vec![
            OptionSegment::new("factures", "Factures"),
            OptionSegment::new("prelevements", "Prélèvements"),
            OptionSegment::new("relances", "Relances"),
            OptionSegment::new("parametrage", "Tarifs"),
            OptionSegment::new("export", "Export comptable"),
            OptionSegment::new("periodes", "Clôture"),
        ]/>
        {move || match onglet.get().as_str() {
            "prelevements" => view! { <OngletPrelevements gestion=gestion/> }.into_any(),
            "relances" => view! { <OngletRelances gestion=gestion/> }.into_any(),
            "parametrage" => view! { <OngletParametrage gestion=gestion/> }.into_any(),
            "export" => view! { <OngletExport droit=exporter/> }.into_any(),
            "periodes" => view! { <periodes::OngletPeriodes/> }.into_any(),
            _ => view! { <OngletFactures gestion=gestion/> }.into_any(),
        }}
    }
}

fn refus(e: &ApiError) -> bool {
    matches!(e, ApiError::Interdit(_))
}

// ---------------------------------------------------------------------------
// Factures, génération, émission, avoirs, règlements
// ---------------------------------------------------------------------------

#[component]
fn OngletFactures(gestion: Signal<bool>) -> impl IntoView {
    let filtre = RwSignal::new("emise".to_string());
    let factures = LocalResource::new(move || {
        let f = filtre.get();
        async move {
            let statut = (f != "tous").then_some(f);
            session::client().factures_finances(statut.as_deref()).await
        }
    });
    let recharger = Callback::new(move |_| factures.refetch());
    let detail = RwSignal::new(None::<Uuid>);
    view! {
        <Show when=move || gestion.get()>
            <Generation recharger=recharger/>
        </Show>
        <section class="pile" aria-labelledby="fin-factures">
            <h2 id="fin-factures">"Pièces"</h2>
            <Segmente nom="fin-filtre" legende="Afficher" valeur=filtre options=vec![
                OptionSegment::new("brouillon", "Brouillons"),
                OptionSegment::new("emise", "Émises"),
                OptionSegment::new("soldee", "Soldées"),
                OptionSegment::new("tous", "Toutes"),
            ]/>
            {move || match factures.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement des factures…"/> }.into_any(),
                Some(Err(e)) if refus(&e) => view! { <AccesRefuse message="La comptabilité est réservée aux personnes qui en ont le droit."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(liste)) => view! { <TableFactures factures=liste gestion=gestion detail=detail recharger=recharger/> }.into_any(),
            }}
        </section>
        {move || detail.get().map(|id| view! { <DetailFacture id=id gestion=gestion recharger=recharger/> })}
    }
}

#[component]
fn Generation(recharger: Callback<()>) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let rapport = RwSignal::new(None::<String>);
    let ventilation =
        RwSignal::new(Vec::<ent_web_api::types_finances::VentilationGenerationDto>::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let lancer = move |apercu: bool| {
        let a = annee.get_untracked().trim().to_string();
        if !annee_valide(&a) {
            ecriture
                .erreur
                .set(Some("Année scolaire au format AAAA-AAAA.".into()));
            return;
        }
        ecriture.lancer(async move {
            let r = session::client()
                .generer_annee(&GenerationBody {
                    annee_scolaire: a,
                    apercu,
                })
                .await?;
            let texte = format!(
                "{} : {} élève(s), {} ligne(s) {}, {} déjà présente(s), {} ; {} anomalie(s).",
                if r.apercu { "Aperçu" } else { "Génération" },
                r.eleves,
                r.lignes_creees,
                if r.apercu { "à créer" } else { "créées" },
                r.lignes_deja_presentes,
                euros(r.montant_centimes),
                r.anomalies.len()
            );
            let detail: Vec<String> = r
                .anomalies
                .iter()
                .map(|a| format!("{} : {}", a.eleve, a.motif))
                .collect();
            ventilation.set(r.ventilation);
            rapport.set(Some(if detail.is_empty() {
                texte
            } else {
                format!("{texte} {}", detail.join(" ; "))
            }));
            // Le compte rendu s'affiche une seule fois, dans l'encadré.
            Ok(if r.apercu {
                "Aperçu terminé."
            } else {
                "Génération terminée."
            }
            .to_string())
        });
    };
    view! {
        <details class="pile">
            <summary>"Génération annuelle depuis les inscriptions validées"</summary>
            <p>"Les lignes sont créées en brouillon, une seule fois par élève, article et foyer payeur ; relancer la génération ne double rien."</p>
            <ChampTexte id="fin-gen-annee" libelle="Année scolaire" valeur=annee placeholder="2027-2028" requis=true/>
            <div class="fin-rangee">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(true))>"Aperçu"</Bouton>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Générer"</Bouton>
            </div>
            <Confirmation ouvert=confirmer id="fin-gen-confirmer" titre="Générer les factures de l'année ?"
                message="Les brouillons seront créés pour chaque foyer payeur. Rien n'est envoyé aux familles avant l'émission."
                libelle_confirmer="Générer" on_confirmer=Callback::new(move |_| lancer(false))/>
            <RetourEcriture ecriture=ecriture/>
            {move || rapport.get().map(|r| view! { <Alerte niveau=Niveau::Info titre=r/> })}
            {move || (!ventilation.with(Vec::is_empty)).then(|| view! {
                <div class="fin-defilement"><table class="fin-tableau">
                    <caption>"Totaux de l'année, face à l'année précédente"</caption>
                    <thead><tr><th scope="col">"Vue"</th><th scope="col">"Valeur"</th><th scope="col">"Année"</th><th scope="col">"Année précédente"</th><th scope="col">"Écart"</th></tr></thead>
                    <tbody>{ventilation.get().into_iter().map(|v| view! {
                        <tr>
                            <td>{v.axe.clone()}</td><th scope="row">{v.cle.clone()}</th>
                            <td class="fin-nombre">{euros(v.montant_centimes)}</td>
                            <td class="fin-nombre">{euros(v.montant_precedent_centimes)}</td>
                            <td class="fin-nombre">{euros(v.montant_centimes - v.montant_precedent_centimes)}</td>
                        </tr>
                    }).collect_view()}</tbody>
                </table></div>
            })}
        </details>
    }
}

#[component]
fn TableFactures(
    factures: Vec<FactureResumeDto>,
    gestion: Signal<bool>,
    detail: RwSignal<Option<Uuid>>,
    recharger: Callback<()>,
) -> impl IntoView {
    if factures.is_empty() {
        return view! { <EtatVide titre="Aucune pièce" message="Aucune facture ni aucun avoir dans cette catégorie."/> }.into_any();
    }
    let cochees = RwSignal::new(Vec::<Uuid>::new());
    let liste = StoredValue::new(factures.clone());
    let selection = Memo::new(move |_| liste.with_value(|l| emettables(l, &cochees.get())));
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    // FAC-158 : au-delà de 20 pièces, cinq tirées au hasard se relisent avant d'émettre.
    let echantillon = RwSignal::new(None::<(Vec<Uuid>, Vec<FactureResumeDto>)>);
    let relu = Memo::new(move |_| {
        let ids = selection.get();
        ids.len() <= 20 || echantillon.with(|e| e.as_ref().is_some_and(|(v, _)| *v == ids))
    });
    let tirer = Callback::new(move |_| {
        let ids = selection.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().echantillon_emission(ids.clone()).await?;
            echantillon.try_set(Some((ids, r.pieces)));
            Ok("Cinq pièces tirées : ouvrez-les et relisez-les avant d'émettre.".to_string())
        });
    });
    let emettre = Callback::new(move |_| {
        let ids = selection.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().emettre_factures(ids).await?;
            Ok(format!(
                "{} pièce(s) émise(s){}.",
                r.emises.len(),
                if r.refus.is_empty() {
                    String::new()
                } else {
                    format!(
                        ", {} refusée(s) : {}",
                        r.refus.len(),
                        r.refus
                            .iter()
                            .map(|x| x.motif.clone())
                            .collect::<Vec<_>>()
                            .join(" ; ")
                    )
                }
            ))
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Pièces de facturation"</caption>
            <thead><tr>
                <th scope="col"><span class="ui-sr">"Sélection"</span></th>
                <th scope="col">"Pièce"</th><th scope="col">"Foyer"</th><th scope="col">"Libellé"</th>
                <th scope="col">"État"</th><th scope="col">"Total"</th><th scope="col">"Reste dû"</th><th scope="col">"Détail"</th>
            </tr></thead>
            <tbody>
                {factures.into_iter().map(|f| {
                    let id = f.id;
                    let brouillon = f.statut == "brouillon";
                    let libelle_case = format!("Sélectionner {}", f.libelle);
                    view! {
                        <tr>
                            <td>{brouillon.then(|| view! {
                                <input type="checkbox" aria-label=libelle_case.clone()
                                    prop:checked=move || cochees.with(|c| c.contains(&id))
                                    on:change=move |_| cochees.update(|c| if let Some(i) = c.iter().position(|x| *x == id) { c.remove(i); } else { c.push(id); })/>
                            })}</td>
                            <th scope="row">{f.numero.clone()}</th>
                            <td>{f.foyer.clone()}</td>
                            <td>{f.libelle.clone()}</td>
                            <td><Badge libelle=libelle_statut(&f.statut, &f.type_piece) ton=ton_statut(&f.statut)/></td>
                            <td class="fin-nombre">{euros(f.total_centimes)}</td>
                            <td class="fin-nombre">{euros(f.reste_centimes)}</td>
                            <td>
                                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| detail.set(Some(id)))>"Ouvrir"</Bouton>
                                {(!brouillon).then(|| view! {
                                    " "
                                    <a href=format!("/web/api/facturation/factures/{id}/pdf") download=format!("facture-{}.pdf", f.numero)
                                        aria-label=format!("Télécharger {} en PDF", f.numero)>"PDF"</a>
                                })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table></div>
        {move || (selection.get().len() > 20).then(|| view! {
            <div class="pile">
                <p>"Plus de 20 pièces : relisez d'abord un échantillon."</p>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=tirer>"Tirer 5 pièces à relire"</Bouton>
                {move || echantillon.get().filter(|(v, _)| *v == selection.get()).map(|(_, pieces)| view! {
                    <ul aria-label="Échantillon à relire">
                        {pieces.into_iter().map(|f| {
                            let id = f.id;
                            view! {
                                <li>{format!("{} · {} · {}", f.numero, f.foyer, euros(f.total_centimes))}" "
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| detail.set(Some(id)))>"Ouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                })}
            </div>
        })}
        <Show when=move || gestion.get()>
            <div class="fin-rangee">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                    desactive=Signal::derive(move || selection.get().is_empty() || !relu.get())
                    on_click=Callback::new(move |_| confirmer.set(true))>
                    {move || format!("Émettre la sélection ({}, {})", selection.get().len(), liste.with_value(|l| euros(total_selection(l, &selection.get()))))}
                </Bouton>
            </div>
        </Show>
        <Confirmation ouvert=confirmer id="fin-emettre" titre="Émettre ces pièces ?"
            message="Une pièce émise reçoit son numéro définitif et ne se modifie plus (correction par avoir) ; les payeurs avec un compte sont notifiés."
            libelle_confirmer="Émettre" on_confirmer=emettre/>
    }.into_any()
}

#[component]
fn DetailFacture(id: Uuid, gestion: Signal<bool>, recharger: Callback<()>) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().facture_finances(id).await });
    let recharger_detail = Callback::new(move |_| {
        detail.refetch();
        recharger.run(());
    });
    // Le détail s'ouvre sous la liste : y amener l'écran et le clavier.
    let titre = NodeRef::<leptos::html::H2>::new();
    Effect::new(move |_| {
        if let Some(h) = titre.get() {
            let _ = h.focus();
        }
    });
    view! {
        <section class="pile carte" aria-labelledby="fin-detail">
            <h2 id="fin-detail" tabindex="-1" node_ref=titre>"Détail de la pièce"</h2>
            {move || match detail.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du détail…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger_detail/> }.into_any(),
                Some(Ok(d)) => view! { <ContenuDetail d=d gestion=gestion recharger=recharger_detail/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuDetail(
    d: FactureDetailDto,
    gestion: Signal<bool>,
    recharger: Callback<()>,
) -> impl IntoView {
    let f = d.facture.clone();
    let id = f.id;
    let foyer = f.foyer_id;
    let peut_avoir = f.type_piece == "facture" && f.statut != "brouillon";
    let peut_regler = f.type_piece == "facture" && f.statut == "emise";
    let lignes_avoir: Vec<(Uuid, String)> = d
        .lignes
        .iter()
        .filter(|l| l.total_centimes > 0)
        .map(|l| {
            let eleve = l.eleve.clone().unwrap_or_default();
            (
                l.id,
                format!("{} {} ({})", eleve, l.libelle, euros(l.total_centimes)),
            )
        })
        .collect();
    let lignes_avoir = StoredValue::new(lignes_avoir);
    view! {
        <p>
            <strong>{f.numero.clone()}</strong>" — "{f.libelle.clone()}" — "{f.foyer.clone()}" — "
            <Badge libelle=libelle_statut(&f.statut, &f.type_piece) ton=ton_statut(&f.statut)/>
        </p>
        <p>{format!("Total {} ; réglé {} ; reste {}", euros(f.total_centimes), euros(f.regle_centimes), euros(f.reste_centimes))}</p>
        <div class="fin-defilement"><table class="fin-tableau">
            <caption>"Lignes"</caption>
            <thead><tr><th scope="col">"Élève"</th><th scope="col">"Libellé"</th><th scope="col">"Période"</th><th scope="col">"Montant"</th></tr></thead>
            <tbody>
                {d.lignes.into_iter().map(|l| view! {
                    <tr>
                        <td>{l.eleve.unwrap_or_default()}</td>
                        <th scope="row">{l.libelle}</th>
                        <td>{match (l.periode_debut, l.periode_fin) {
                            (Some(a), Some(b)) => format!("{} → {}", a.format("%d/%m/%Y"), b.format("%d/%m/%Y")),
                            _ => String::new(),
                        }}</td>
                        <td class="fin-nombre">{euros(l.total_centimes)}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table></div>
        {(!d.echeances.is_empty()).then(|| view! {
            <div class="fin-defilement"><table class="fin-tableau">
                <caption>"Échéancier"</caption>
                <thead><tr><th scope="col">"Échéance"</th><th scope="col">"Date"</th><th scope="col">"Montant"</th><th scope="col">"Couvert"</th><th scope="col">"État"</th></tr></thead>
                <tbody>
                    {d.echeances.into_iter().map(|e| view! {
                        <tr>
                            <th scope="row">{e.libelle.clone()}</th>
                            <td>{e.date_echeance.format("%d/%m/%Y").to_string()}</td>
                            <td class="fin-nombre">{euros(e.montant_centimes)}</td>
                            <td class="fin-nombre">{euros(e.couvert_centimes)}</td>
                            <td>{let (libelle, ton) = pastille_echeance(&e); view! { <Badge libelle=libelle ton=ton/> }}
                                {e.prelevement.map(|p| format!(" ({})", libelle_prelevement(&p)))}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table></div>
        })}
        {(!d.lettrages.is_empty()).then(|| view! {
            <ul aria-label="Imputations et lettrage">
                {d.lettrages.into_iter().map(|l| view! {
                    <li>{format!("{} {} — {}", if l.piece == "avoir" { "Avoir" } else { "Encaissement" }, euros(l.montant_centimes),
                        if l.code.is_empty() { "non lettré".to_string() } else { format!("lettrage {}", l.code) })}</li>
                }).collect_view()}
            </ul>
        })}
        <Show when=move || gestion.get() && peut_avoir>
            <FormAvoir facture=id lignes=lignes_avoir.get_value() recharger=recharger/>
        </Show>
        <Show when=move || gestion.get() && peut_regler>
            <FormReglement foyer=foyer recharger=recharger/>
        </Show>
    }
}

#[component]
fn FormAvoir(facture: Uuid, lignes: Vec<(Uuid, String)>, recharger: Callback<()>) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let par_ligne: Vec<(Uuid, String, RwSignal<String>)> = lignes
        .into_iter()
        .map(|(id, libelle)| (id, libelle, RwSignal::new(String::new())))
        .collect();
    let saisies = StoredValue::new(par_ligne.clone());
    let creer = Callback::new(move |_| {
        let mut lignes = Vec::new();
        for (ligne_id, _, saisie) in saisies.get_value() {
            let v = saisie.get_untracked();
            if !v.trim().is_empty() {
                match centimes_depuis_saisie(&v) {
                    Ok(montant_centimes) => lignes.push(AvoirLigneBody {
                        ligne_id,
                        montant_centimes,
                    }),
                    Err(e) => return ecriture.erreur.set(Some(e)),
                }
            }
        }
        let m = montant.get_untracked();
        let montant_centimes = if m.trim().is_empty() {
            None
        } else {
            match centimes_depuis_saisie(&m) {
                Ok(c) => Some(c),
                Err(e) => return ecriture.erreur.set(Some(e)),
            }
        };
        let b = AvoirBody {
            motif: motif.get_untracked(),
            montant_centimes,
            lignes,
        };
        ecriture.lancer(async move {
            let d = session::client().creer_avoir(facture, &b).await?;
            Ok(format!(
                "Avoir {} préparé (brouillon, à émettre).",
                euros(d.facture.total_centimes)
            ))
        });
    });
    let confirmer_correction = RwSignal::new(false);
    let corriger = Callback::new(move |_| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            let d = session::client().corriger_facture(facture, m).await?;
            Ok(format!(
                "Avoir total et nouveau brouillon de {} préparés : ajustez le brouillon, puis émettez les deux.",
                euros(d.facture.total_centimes)
            ))
        });
    });
    view! {
        <details class="pile">
            <summary>"Créer un avoir ou corriger"</summary>
            <ChampTexte id="fin-avoir-motif" libelle="Motif" valeur=motif requis=true/>
            <ChampTexte id="fin-avoir-montant" libelle="Montant (vide : avoir total)" valeur=montant inputmode="decimal"/>
            <fieldset class="pile">
                <legend>"Ou ligne par ligne (laisser vide les lignes à ne pas créditer)"</legend>
                {par_ligne.into_iter().enumerate().map(|(i, (_, libelle, saisie))| view! {
                    <ChampTexte id=format!("fin-avoir-ligne-{i}") libelle=libelle valeur=saisie inputmode="decimal"/>
                }).collect_view()}
            </fieldset>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Préparer l'avoir"</Bouton>
            <Confirmation ouvert=confirmer id="fin-avoir-confirmer" titre="Préparer cet avoir ?"
                message="L'avoir est créé en brouillon ; il sera imputé sur la facture à son émission."
                libelle_confirmer="Préparer" on_confirmer=creer/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer_correction.set(true))>"Corriger la facture"</Bouton>
            <Confirmation ouvert=confirmer_correction id="fin-corriger-confirmer" titre="Corriger cette facture ?"
                message="Un avoir de tout ce qui reste et un nouveau brouillon qui reprend ses lignes sont préparés. Ce qui a été payé reste au crédit du compte."
                libelle_confirmer="Préparer" on_confirmer=corriger/>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

#[component]
fn FormReglement(foyer: Uuid, recharger: Callback<()>) -> impl IntoView {
    let montant = RwSignal::new(String::new());
    let moyen = RwSignal::new("cheque".to_string());
    let reference = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(recharger);
    let enregistrer = Callback::new(move |_| {
        let montant_centimes = match centimes_depuis_saisie(&montant.get_untracked()) {
            Ok(c) => c,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let r = reference.get_untracked();
        let b = ReglementBody {
            foyer_id: foyer,
            montant_centimes,
            moyen: moyen.get_untracked(),
            reference: (!r.trim().is_empty()).then_some(r),
            recu_le: None,
        };
        ecriture.lancer(async move {
            let r = session::client().enregistrer_reglement(&b).await?;
            Ok(format!(
                "Règlement de {} imputé sur {} facture(s){}.",
                euros(r.montant_centimes),
                r.imputations.len(),
                if r.non_impute_centimes > 0 {
                    format!(" ; {} au crédit du foyer", euros(r.non_impute_centimes))
                } else {
                    String::new()
                }
            ))
        });
    });
    view! {
        <details class="pile">
            <summary>"Enregistrer un règlement du foyer"</summary>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); enregistrer.run(()); }>
                <ChampTexte id="fin-reg-montant" libelle="Montant reçu" valeur=montant inputmode="decimal" requis=true/>
                <Selection id="fin-reg-moyen" libelle="Moyen" valeur=moyen
                    options=MOYENS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
                <ChampTexte id="fin-reg-ref" libelle="Référence (n° de chèque, virement…)" valeur=reference/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

// ---------------------------------------------------------------------------
// Prélèvements et rejets
// ---------------------------------------------------------------------------

#[component]
fn OngletPrelevements(gestion: Signal<bool>) -> impl IntoView {
    let prelevements = LocalResource::new(|| async { session::client().prelevements(None).await });
    let rejets = LocalResource::new(|| async { session::client().rejets().await });
    let recharger = Callback::new(move |_| {
        prelevements.refetch();
        rejets.refetch();
    });
    let date_exec = RwSignal::new(String::new());
    let format = RwSignal::new("pain008".to_string());
    let fichier = RwSignal::new(None::<(String, String)>);
    let ecriture = Ecriture::nouveau(recharger);
    // Retraits et réductions montrés avant le fichier : un second clic les confirme.
    let ecarts = RwSignal::new(Vec::<AjustementLotDto>::new());
    let ecartes = RwSignal::new(Vec::<FoyerEcarteDto>::new());
    let reprendre = Callback::new(move |foyer: Uuid| {
        ecriture.lancer(async move {
            let corps = ModePaiementBody {
                mode: "prelevement".into(),
                motif: Some("nouveau mandat après rejet".into()),
            };
            session::client()
                .modifier_mode_paiement(foyer, &corps)
                .await?;
            ecartes.update(|l| l.retain(|e| e.foyer_id != foyer));
            Ok("Foyer remis au prélèvement : relancez la préparation.".into())
        });
    });
    // La liste vaut pour la date de l'aperçu : elle se vide dès que la date change.
    let lot = RwSignal::new(Vec::<FoyerLotDto>::new());
    let date_lot = RwSignal::new(None);
    Effect::new(move |_| {
        if date(&date_exec.get()) != date_lot.get_untracked() {
            lot.set(Vec::new());
        }
    });
    let apercu = Callback::new(move |_| {
        let Some(d) = date(&date_exec.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Date d'exécution attendue.".into()));
        };
        ecriture.lancer(async move {
            let r = session::client()
                .apercu_prelevements(&PreparationBody { date_execution: d })
                .await?;
            date_lot.set(Some(d));
            lot.set(r.lignes.clone());
            ecartes.set(r.ecartes.clone());
            Ok(format!(
                "{} famille(s), {} à prélever. Rien n'est encore créé ni envoyé.",
                r.lignes.len(),
                euros(r.montant_centimes)
            ))
        });
    });
    let retirer = Callback::new(move |foyer: Uuid| {
        let Some(d) = date_lot.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            let corps = ReportLotBody {
                foyer_id: foyer,
                jusqu_au: d,
                motif: "retiré de ce lot par la comptabilité".into(),
            };
            session::client().reporter_du_lot(&corps).await?;
            lot.update(|l| l.retain(|x| x.foyer_id != foyer));
            Ok("Famille retirée de ce lot.".into())
        });
    });
    let preparer = Callback::new(move |_| {
        let Some(d) = date(&date_exec.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Date d'exécution attendue.".into()));
        };
        ecriture.lancer(async move {
            // Le lot est créé : le retrait depuis l'aperçu n'a plus de sens.
            lot.set(Vec::new());
            let r = session::client().preparer_prelevements(&PreparationBody { date_execution: d }).await?;
            ecartes.set(r.ecartes.clone());
            Ok(format!(
                "{} prélèvement(s) préparé(s) pour {}, {} pré-notification(s) envoyée(s) ; {} foyer(s) écarté(s).",
                r.prelevements_crees, euros(r.montant_centimes), r.prenotifications, r.ecartes.len()
            ))
        });
    });
    let exporter = Callback::new(move |_| {
        let Some(d) = date(&date_exec.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Date d'exécution attendue.".into()));
        };
        let f = format.get_untracked();
        ecriture.lancer(async move {
            let demande = ExportPrelevementsBody {
                date_execution: d,
                format: Some(f.clone()),
            };
            let trouves = session::client().controler_lot(&demande).await?;
            if trouves != ecarts.get_untracked() {
                let n = trouves.len();
                ecarts.set(trouves);
                if n > 0 {
                    return Ok(format!(
                        "{n} ligne(s) à retirer ou réduire : vérifiez la liste, puis cliquez de nouveau sur « Exporter le fichier »."
                    ));
                }
            }
            let contenu = session::client().exporter_prelevements(&demande).await?;
            let (mime, ext) = if f == "csv" {
                ("text/csv", "csv")
            } else {
                ("application/xml", "xml")
            };
            fichier.set(Some((
                lien_telechargement(&contenu, mime),
                format!("prelevements-{d}.{ext}"),
            )));
            Ok(
                "Fichier de prélèvements prêt : enregistrez-le puis remettez-le à la banque."
                    .into(),
            )
        });
    });
    let executer = Callback::new(move |_| {
        let Some(d) = date(&date_exec.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Date d'exécution attendue.".into()));
        };
        ecriture.lancer(async move {
            let r = session::client()
                .constater_execution(&ExecutionBody { date_execution: d })
                .await?;
            Ok(format!(
                "{} prélèvement(s) encaissé(s), {}.",
                r.executes,
                euros(r.montant_centimes)
            ))
        });
    });
    view! {
        <Show when=move || gestion.get()>
            <section class="pile carte" aria-labelledby="fin-sepa">
                <h2 id="fin-sepa">"Lot de prélèvements"</h2>
                <p>"Préparer : une ligne par échéance arrivée à terme, pré-notification envoyée aux payeurs (délai paramétré). Exporter : fichier remis à la banque. Exécution : à constater après la date, sans rejet reçu."</p>
                <ChampTexte id="fin-sepa-date" libelle="Date d'exécution" genre="date" valeur=date_exec requis=true/>
                <Selection id="fin-sepa-format" libelle="Format du fichier" valeur=format options=vec![
                    ("pain008".to_string(), "SEPA pain.008 (XML)".to_string()),
                    ("csv".to_string(), "CSV".to_string()),
                ]/>
                <div class="fin-rangee">
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=apercu>"Voir le lot"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=preparer>"Préparer et pré-notifier"</Bouton>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=exporter>"Exporter le fichier"</Bouton>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=executer>"Constater l'exécution"</Bouton>
                </div>
                <RetourEcriture ecriture=ecriture/>
                {move || (!lot.get().is_empty()).then(|| view! {
                    <ul aria-label="Familles du lot">
                        {lot.get().into_iter().map(|x| {
                            let foyer = x.foyer_id;
                            view! {
                                <li>{format!("{} : {}", x.foyer, euros(x.montant_centimes))}
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| retirer.run(foyer))>"Retirer de ce lot"</Bouton></li>
                            }
                        }).collect_view()}
                    </ul>
                })}
                {move || (!ecartes.get().is_empty()).then(|| view! {
                    <ul aria-label="Foyers écartés du lot">
                        {ecartes.get().into_iter().map(|e| {
                            let foyer = e.foyer_id;
                            view! {
                                <li>{format!("{} : {}", e.foyer, e.motif)}{e.retour_propose.then(|| view! {
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| reprendre.run(foyer))>"Remettre au prélèvement"</Bouton>
                                })}</li>
                            }
                        }).collect_view()}
                    </ul>
                })}
                {move || (!ecarts.get().is_empty()).then(|| view! {
                    <ul aria-label="Lignes retirées ou réduites">
                        {ecarts.get().into_iter().map(|e| view! {
                            <li>{format!("{}, facture {} : {} au lieu de {}", e.foyer, e.facture_numero,
                                if e.nouveau_centimes == 0 { "retiré".to_string() } else { euros(e.nouveau_centimes) },
                                euros(e.montant_centimes))}</li>
                        }).collect_view()}
                    </ul>
                })}
                {move || fichier.get().map(|(href, nom)| view! {
                    <p><a href=href download=nom.clone()>{format!("Enregistrer {nom}")}</a></p>
                })}
            </section>
        </Show>
        <section class="pile" aria-labelledby="fin-prelevements">
            <h2 id="fin-prelevements">"Prélèvements"</h2>
            {move || match prelevements.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement des prélèvements…"/> }.into_any(),
                Some(Err(e)) if refus(&e) => view! { <AccesRefuse message="Accès réservé à la comptabilité."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun prélèvement" message="Préparez un lot à une date d'exécution."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Lot de prélèvements"</caption>
                        <thead><tr><th scope="col">"Foyer"</th><th scope="col">"Facture"</th><th scope="col">"Date"</th>
                            <th scope="col">"Montant"</th><th scope="col">"IBAN"</th><th scope="col">"État"</th><th scope="col">"Rejet"</th></tr></thead>
                        <tbody>
                            {l.into_iter().map(|p| {
                                let exporte = p.statut == "exporte";
                                view! {
                                    <tr>
                                        <th scope="row">{p.foyer.clone()}</th>
                                        <td>{p.facture_numero.clone()}</td>
                                        <td>{p.date_execution.format("%d/%m/%Y").to_string()}</td>
                                        <td class="fin-nombre">{euros(p.montant_centimes)}</td>
                                        <td>{p.iban_masque.clone()}</td>
                                        <td>{libelle_prelevement(&p.statut)}{(p.presentation > 1).then(|| format!(" (présentation {})", p.presentation))}</td>
                                        <td>{(exporte && gestion.get_untracked()).then(|| view! { <SaisieRejet prelevement=p.id recharger=recharger/> })}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any(),
            }}
        </section>
        <section class="pile" aria-labelledby="fin-rejets">
            <h2 id="fin-rejets">"Rejets traités"</h2>
            {move || match rejets.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des rejets…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun rejet" message="Aucun rejet de prélèvement n'a été traité."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Rejets de prélèvement"</caption>
                        <thead><tr><th scope="col">"Foyer"</th><th scope="col">"Motif"</th><th scope="col">"Montant"</th><th scope="col">"Frais"</th><th scope="col">"Suite"</th></tr></thead>
                        <tbody>
                            {l.into_iter().map(|r| view! {
                                <tr>
                                    <th scope="row">{r.foyer}</th>
                                    <td>{format!("{} — {}", r.code_motif, r.libelle_motif)}</td>
                                    <td class="fin-nombre">{euros(r.montant_centimes)}</td>
                                    <td class="fin-nombre">{euros(r.frais_centimes)}</td>
                                    <td>{libelle_suite(&r.suite)}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn SaisieRejet(prelevement: Uuid, recharger: Callback<()>) -> impl IntoView {
    let code = RwSignal::new("AM04".to_string());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let id_sel = format!("fin-rejet-{}", prelevement.simple());
    let id_dlg = format!("fin-rejet-dlg-{}", prelevement.simple());
    let traiter = Callback::new(move |_| {
        let c = code.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().traiter_rejet(prelevement, &c).await?;
            Ok(format!("Rejet traité : {}.", libelle_suite(&r.suite)))
        });
    });
    view! {
        <Selection id=id_sel libelle="Motif" valeur=code
            options=CODES_REJET.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
        <Bouton taille=Taille::Compacte variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Enregistrer le rejet"</Bouton>
        <Confirmation ouvert=confirmer id=id_dlg titre="Enregistrer ce rejet ?" danger=true
            message="L'échéance est rouverte, le payeur est prévenu ; des frais peuvent être facturés et, selon le motif, le foyer repasse au paiement manuel."
            libelle_confirmer="Enregistrer le rejet" on_confirmer=traiter/>
        <RetourEcriture ecriture=ecriture/>
    }
}

// ---------------------------------------------------------------------------
// Relances (confirmation humaine)
// ---------------------------------------------------------------------------

#[component]
fn OngletRelances(gestion: Signal<bool>) -> impl IntoView {
    let relances = LocalResource::new(|| async { session::client().relances(None).await });
    let recharger = Callback::new(move |_| relances.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    let proposer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session::client().proposer_relances().await?;
            Ok(format!(
                "{} relance(s) proposée(s) : rien n'est envoyé avant votre confirmation.",
                r.proposees.len()
            ))
        });
    });
    view! {
        <Show when=move || gestion.get()>
            <div class="fin-rangee">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=proposer>"Rechercher les retards"</Bouton>
            </div>
        </Show>
        <RetourEcriture ecriture=ecriture/>
        {move || match relances.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des relances…"/> }.into_any(),
            Some(Err(e)) if refus(&e) => view! { <AccesRefuse message="Accès réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune relance" message="Aucune échéance en retard n'a été relevée."/> }.into_any(),
            Some(Ok(l)) => view! {
                <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Relances"</caption>
                    <thead><tr><th scope="col">"Foyer"</th><th scope="col">"Facture"</th><th scope="col">"Palier"</th>
                        <th scope="col">"Dû"</th><th scope="col">"Retard"</th><th scope="col">"État"</th><th scope="col">"Décision"</th></tr></thead>
                    <tbody>
                        {l.into_iter().map(|r| {
                            let id = r.id;
                            let proposee = r.statut == "proposee";
                            let decider = move |confirmer: bool| {
                                ecriture.lancer(async move {
                                    let r = session::client().decider_relance(id, confirmer).await?;
                                    Ok(format!("Relance « {} » : {}.", r.libelle, libelle_relance(&r.statut).to_lowercase()))
                                });
                            };
                            view! {
                                <tr>
                                    <th scope="row">{r.foyer.clone()}</th>
                                    <td>{r.facture_numero.clone()}</td>
                                    <td>{format!("{} — {}", r.palier, r.libelle)}</td>
                                    <td class="fin-nombre">{euros(r.montant_du_centimes)}</td>
                                    <td>{format!("{} j", r.jours_retard)}</td>
                                    <td><Badge libelle=libelle_relance(&r.statut) ton=if proposee { TonEtat::Avertissement } else { TonEtat::Neutre }/></td>
                                    <td>{(proposee && gestion.get_untracked()).then(|| view! {
                                        <Bouton taille=Taille::Compacte variante=Variante::Primaire on_click=Callback::new(move |_| decider(true))>"Envoyer"</Bouton>
                                        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| decider(false))>"Ne pas envoyer"</Bouton>
                                    })}</td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table></div>
            }.into_any(),
        }}
    }
}

// ---------------------------------------------------------------------------
// Paramétrage : paramètres, articles, tarifs
// ---------------------------------------------------------------------------

#[component]
fn OngletParametrage(gestion: Signal<bool>) -> impl IntoView {
    let params = LocalResource::new(|| async { session::client().parametres_finances().await });
    let articles = LocalResource::new(|| async { session::client().articles_finances().await });
    let annee = RwSignal::new(String::new());
    let tarifs = LocalResource::new(move || {
        let a = annee.get();
        async move {
            if annee_valide(&a) {
                session::client().tarifs(a.trim()).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let recharger = Callback::new(move |_| {
        params.refetch();
        articles.refetch();
        tarifs.refetch();
    });
    view! {
        {move || match params.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des paramètres…"/> }.into_any(),
            Some(Err(e)) if refus(&e) => view! { <AccesRefuse message="Accès réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(p)) => view! {
                <section class="pile carte" aria-labelledby="fin-params">
                    <h2 id="fin-params">"Paramètres"</h2>
                    <ul>
                        <li>{format!("Année facturée : {} mois à partir du mois {}", p.nb_mois, p.mois_debut)}</li>
                        <li>{format!("Pré-notification : {} jours avant le prélèvement", p.jours_prenotification)}</li>
                        <li>{if p.jour_prelevement > 0 { format!("Prélèvements le {} du mois", p.jour_prelevement) } else { "Prélèvement le jour de chaque échéance".to_string() }}</li>
                        <li>{format!("Retour au paiement manuel après {} rejet(s)", p.rejets_avant_manuel)}</li>
                        <li>{format!("Facture ponctuelle : à payer {} jours après l'émission", p.delai_echeance_famille_jours)}</li>
                        <li>{format!("Remise d'ordre : absence justifiée de {} jours ou plus", p.seuil_absence_jours)}</li>
                        <li>{format!("Créancier SEPA : {} — {} — ICS {}", p.crediteur_nom.clone().unwrap_or_else(|| "non renseigné".into()),
                            p.crediteur_iban.clone().unwrap_or_else(|| "IBAN non renseigné".into()), p.crediteur_ics.clone().unwrap_or_default())}</li>
                        <li>{format!("Relances : {}", p.paliers.iter().map(|x| format!("{} à {} j", x.libelle, x.jours_retard)).collect::<Vec<_>>().join(", "))}</li>
                    </ul>
                    <Show when=move || gestion.get()>
                        <FormCrediteur recharger=recharger/>
                    </Show>
                </section>
            }.into_any(),
        }}
        <section class="pile" aria-labelledby="fin-articles">
            <h2 id="fin-articles">"Articles"</h2>
            {move || match articles.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des articles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|a| view! { <li>{format!("{} — {} ({}, compte {})", a.code, a.libelle, a.categorie, a.compte_produit)}</li> }).collect_view()}</ul>
                    <Show when=move || gestion.get()><FormArticle recharger=recharger/></Show>
                }.into_any(),
            }}
        </section>
        <section class="pile" aria-labelledby="fin-tarifs">
            <h2 id="fin-tarifs">"Grille tarifaire"</h2>
            <crate::modules::deliberations_organisme::DecisionsOrganisme/>
            <ChampTexte id="fin-tarifs-annee" libelle="Année scolaire" valeur=annee placeholder="2027-2028"/>
            {move || match tarifs.get() {
                None | Some(Ok(None)) => view! { <p>"Indiquez une année pour afficher sa grille."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Grille tarifaire"</caption>
                        <thead><tr><th scope="col">"Article"</th><th scope="col">"Niveau"</th><th scope="col">"Régime"</th><th scope="col">"Quotient"</th><th scope="col">"Montant annuel"</th></tr></thead>
                        <tbody>{l.into_iter().map(|t| view! {
                            <tr>
                                <th scope="row">{format!("{} ({})", t.article_libelle, t.categorie)}</th>
                                <td>{t.niveau.unwrap_or_else(|| "tous".into())}</td>
                                <td>{t.regime.unwrap_or_else(|| "tous".into())}</td>
                                <td>{match (t.qf_min_centimes, t.qf_max_centimes) {
                                    (None, None) => "tous".to_string(),
                                    (a, b) => format!("{} → {}", a.map(euros).unwrap_or_default(), b.map(euros).unwrap_or_else(|| "…".into())),
                                }}</td>
                                <td class="fin-nombre">{euros(t.montant_annuel_centimes)}</td>
                            </tr>
                        }).collect_view()}</tbody>
                    </table></div>
                    <Show when=move || gestion.get()><FormTarif annee=annee recharger=recharger/></Show>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormCrediteur(recharger: Callback<()>) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let iban = RwSignal::new(String::new());
    let bic = RwSignal::new(String::new());
    let ics = RwSignal::new(String::new());
    let delai = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(recharger);
    let enregistrer = Callback::new(move |_| {
        let opt = |s: RwSignal<String>| {
            let v = s.get_untracked();
            (!v.trim().is_empty()).then_some(v)
        };
        let delai_echeance_famille_jours = match opt(delai) {
            None => None,
            Some(d) => match d.trim().parse::<i16>() {
                Ok(j) if (0..=365).contains(&j) => Some(j),
                _ => {
                    return ecriture.erreur.set(Some(
                        "Délai de paiement : un nombre de jours entre 0 et 365.".into(),
                    ))
                }
            },
        };
        let jour_prelevement = match opt(jour) {
            None => None,
            Some(d) => match d.trim().parse::<i16>() {
                Ok(j) if (0..=28).contains(&j) => Some(j),
                _ => {
                    return ecriture
                        .erreur
                        .set(Some("Jour de prélèvement : de 1 à 28, ou 0.".into()))
                }
            },
        };
        let b = ParametresFinancesBody {
            jour_prelevement,
            delai_echeance_famille_jours,
            crediteur_nom: opt(nom),
            crediteur_iban: opt(iban),
            crediteur_bic: opt(bic),
            crediteur_ics: opt(ics),
            ..Default::default()
        };
        ecriture.lancer(async move {
            session::client().modifier_parametres_finances(&b).await?;
            Ok("Paramètres enregistrés.".into())
        });
    });
    view! {
        <details class="pile">
            <summary>"Modifier le créancier SEPA, le délai de paiement et le jour de prélèvement"</summary>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); enregistrer.run(()); }>
                <ChampTexte id="fin-cr-nom" libelle="Nom du créancier" valeur=nom/>
                <ChampTexte id="fin-cr-iban" libelle="IBAN de l'établissement" valeur=iban aide="Jamais réaffiché en clair."/>
                <ChampTexte id="fin-cr-bic" libelle="BIC" valeur=bic/>
                <ChampTexte id="fin-cr-ics" libelle="Identifiant créancier SEPA (ICS)" valeur=ics/>
                <ChampTexte id="fin-cr-jour" libelle="Jour de prélèvement (1 à 28, 0 : le jour de l'échéance)" valeur=jour
                    aide="Vaut pour les factures émises ensuite."/>
                <ChampTexte id="fin-cr-delai" libelle="Délai de paiement d'une facture ponctuelle (jours)" valeur=delai inputmode="numeric"
                    aide="Vaut pour les prochaines factures ; la facture annuelle suit son échéancier. Laissé vide : inchangé."/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

#[component]
fn FormArticle(recharger: Callback<()>) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let categorie = RwSignal::new("scolarite".to_string());
    let compte = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(recharger);
    let creer = Callback::new(move |_| {
        let c = compte.get_untracked();
        let b = ArticleBody {
            code: code.get_untracked(),
            libelle: libelle.get_untracked(),
            categorie: categorie.get_untracked(),
            compte_produit: (!c.trim().is_empty()).then_some(c),
            actif: None,
        };
        ecriture.lancer(async move {
            let a = session::client().creer_article(&b).await?;
            Ok(format!("Article {} créé.", a.code))
        });
    });
    view! {
        <details class="pile">
            <summary>"Nouvel article"</summary>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); creer.run(()); }>
                <ChampTexte id="fin-art-code" libelle="Code" valeur=code requis=true/>
                <ChampTexte id="fin-art-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <Selection id="fin-art-cat" libelle="Catégorie" valeur=categorie options=vec![
                    ("scolarite".to_string(), "Scolarité".to_string()),
                    ("restauration".to_string(), "Restauration (demi-pension, internat)".to_string()),
                    ("internat".to_string(), "Internat".to_string()),
                    ("frais".to_string(), "Frais annuels".to_string()),
                    ("activite".to_string(), "Activité (consommation)".to_string()),
                ]/>
                <ChampTexte id="fin-art-compte" libelle="Compte de produit" valeur=compte placeholder="706000"/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

#[component]
fn FormTarif(annee: RwSignal<String>, recharger: Callback<()>) -> impl IntoView {
    let articles = LocalResource::new(|| async { session::client().articles_finances().await });
    let article = RwSignal::new(String::new());
    let regime = RwSignal::new(String::new());
    let niveau = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(recharger);
    let creer = Callback::new(move |_| {
        let Ok(article_id) = Uuid::parse_str(&article.get_untracked()) else {
            return ecriture.erreur.set(Some("Choisissez un article.".into()));
        };
        let montant_annuel_centimes = match centimes_depuis_saisie(&montant.get_untracked()) {
            Ok(c) => c,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let (r, n) = (regime.get_untracked(), niveau.get_untracked());
        let b = TarifBody {
            annee_scolaire: annee.get_untracked().trim().to_string(),
            article_id,
            niveau: (!n.trim().is_empty()).then_some(n),
            regime: (!r.is_empty()).then_some(r),
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes,
        };
        ecriture.lancer(async move {
            session::client().creer_tarif(&b).await?;
            Ok("Tarif ajouté.".into())
        });
    });
    view! {
        <details class="pile">
            <summary>"Ajouter un tarif"</summary>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); creer.run(()); }>
                {move || articles.get().and_then(|r| r.ok()).map(|l| {
                    let mut options = vec![(String::new(), "— choisir —".to_string())];
                    options.extend(l.into_iter().map(|a| (a.id.to_string(), format!("{} — {}", a.code, a.libelle))));
                    view! { <Selection id="fin-tarif-article" libelle="Article" valeur=article options=options/> }
                })}
                <Selection id="fin-tarif-regime" libelle="Régime" valeur=regime options=vec![
                    (String::new(), "Tous".to_string()),
                    ("externe".to_string(), "Externe".to_string()),
                    ("demi_pension".to_string(), "Demi-pensionnaire".to_string()),
                    ("interne".to_string(), "Interne".to_string()),
                ]/>
                <ChampTexte id="fin-tarif-niveau" libelle="Niveau (vide : tous)" valeur=niveau/>
                <ChampTexte id="fin-tarif-montant" libelle="Montant annuel" valeur=montant inputmode="decimal" requis=true/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

// ---------------------------------------------------------------------------
// Export comptable
// ---------------------------------------------------------------------------

#[component]
fn OngletExport(droit: Signal<bool>) -> impl IntoView {
    let exports = LocalResource::new(|| async { session::client().exports_comptables().await });
    let recharger = Callback::new(move |_| exports.refetch());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let fichier = RwSignal::new(None::<(String, String)>);
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let exporter = Callback::new(move |_| {
        let (Some(d), Some(f)) = (date(&debut.get_untracked()), date(&fin.get_untracked())) else {
            return ecriture
                .erreur
                .set(Some("Période : dates de début et de fin attendues.".into()));
        };
        ecriture.lancer(async move {
            let e = session::client()
                .exporter_comptabilite(&ExportComptableBody { debut: d, fin: f })
                .await?;
            if let Some(c) = e.contenu.as_deref() {
                fichier.set(Some((
                    lien_telechargement(c, "text/plain"),
                    format!("{}.txt", e.numero),
                )));
            }
            Ok(format!(
                "Export {} : {} écritures, équilibré ({}).",
                e.numero,
                e.nb_ecritures,
                euros(e.total_debit_centimes)
            ))
        });
    });
    view! {
        <Show when=move || droit.get()>
            <section class="pile carte" aria-labelledby="fin-export">
                <h2 id="fin-export">"Nouvel export"</h2>
                <p>"Période close seulement. Chaque pièce n'est exportée qu'une fois ; format scolia_ecritures_v1 (colonnes du fichier des écritures comptables)."</p>
                <ChampTexte id="fin-exp-debut" libelle="Du" genre="date" valeur=debut requis=true/>
                <ChampTexte id="fin-exp-fin" libelle="Au" genre="date" valeur=fin requis=true/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Exporter"</Bouton>
                <Confirmation ouvert=confirmer id="fin-exp-confirmer" titre="Exporter la période ?"
                    message="Les pièces exportées ne seront plus reprises dans un export suivant." libelle_confirmer="Exporter" on_confirmer=exporter/>
                <RetourEcriture ecriture=ecriture/>
                {move || fichier.get().map(|(href, nom)| view! { <p><a href=href download=nom.clone()>{format!("Enregistrer {nom}")}</a></p> })}
            </section>
        </Show>
        <section class="pile" aria-labelledby="fin-exports">
            <h2 id="fin-exports">"Exports réalisés"</h2>
            {move || match exports.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des exports…"/> }.into_any(),
                Some(Err(e)) if refus(&e) => view! { <AccesRefuse message="Accès réservé à la comptabilité."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun export" message="Aucun export comptable n'a encore été produit."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Exports comptables"</caption>
                        <thead><tr><th scope="col">"Export"</th><th scope="col">"Période"</th><th scope="col">"Écritures"</th><th scope="col">"Total"</th><th scope="col">"Empreinte"</th><th scope="col">"Actions"</th></tr></thead>
                        <tbody>{l.into_iter().map(|e| view! {
                            <tr>
                                <th scope="row">{e.numero.clone()}</th>
                                <td>{format!("{} → {}", e.debut.format("%d/%m/%Y"), e.fin.format("%d/%m/%Y"))}</td>
                                <td>{e.nb_ecritures}</td>
                                <td class="fin-nombre">{euros(e.total_debit_centimes)}</td>
                                <td><code>{e.empreinte.chars().take(16).collect::<String>()}"…"</code></td>
                                <td><ActionsExport export=e.clone() droit=droit recharger=recharger fichier=fichier/></td>
                            </tr>
                        }).collect_view()}</tbody>
                    </table></div>
                }.into_any(),
            }}
        </section>
    }
}

/// Re-téléchargement et annulation motivée d'un export déjà réalisé (R-CG14 : les pièces redeviennent exportables).
#[component]
fn ActionsExport(
    export: ExportComptableDto,
    droit: Signal<bool>,
    recharger: Callback<()>,
    fichier: RwSignal<Option<(String, String)>>,
) -> impl IntoView {
    let id = export.id;
    let numero = export.numero.clone();
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let annule = export
        .annule_le
        .map(|le| format!("Annulé le {}", le.format("%d/%m/%Y")));
    view! {
        <Show when=move || droit.get()>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new({
                let numero = numero.clone();
                move |_| {
                    let numero = numero.clone();
                    ecriture.lancer(async move {
                        let e = session::client().export_comptable_contenu(id).await?;
                        if let Some(c) = e.contenu.as_deref() {
                            fichier.set(Some((lien_telechargement(c, "text/plain"), format!("{numero}.txt"))));
                        }
                        Ok(format!("Export {numero} prêt à enregistrer ; la consultation est tracée."))
                    })
                }
            })>"Télécharger de nouveau"</Bouton>
            {annule.clone().map(|t| view! { <span>{t}</span> })}
            {annule.is_none().then(|| view! { <details>
                <summary>"Annuler"</summary>
                <ChampTexte id=format!("fin-exp-motif-{id}") libelle="Motif (5 à 500 caractères)" valeur=motif/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    if !(5..=500).contains(&motif.get_untracked().trim().chars().count()) {
                        return ecriture.erreur.set(Some("Motif de 5 à 500 caractères.".into()));
                    }
                    confirmer.set(true);
                })>"Annuler l'export"</Bouton>
                <Confirmation ouvert=confirmer id=format!("fin-exp-annuler-{id}") titre="Annuler cet export ?"
                    message="Ses pièces redeviendront exportables : si le fichier a déjà été importé en comptabilité, elles y entreraient deux fois." libelle_confirmer="Annuler l'export"
                    on_confirmer=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        ecriture.lancer(async move {
                            session::client().annuler_export_comptable(id, m.trim()).await?;
                            Ok("Export annulé : ses pièces redeviennent exportables.".to_string())
                        })
                    })/>
            </details> })}
            <RetourEcriture ecriture=ecriture/>
        </Show>
    }.into_any()
}
