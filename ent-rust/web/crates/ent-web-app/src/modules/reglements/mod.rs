//! Règlements, reçus et quittances (socle 25, lot P1d) : guichet `/web/reglements` (saisie d'un règlement avec imputation
//! désignée, chèques en série contrôlés contre le bordereau, annulation motivée, reçus stockés) et espace famille
//! `/web/mes-recus` (les reçus des seuls comptes dont la personne est payeuse). Routes d'`ent-api` : `/paiements/reglements*`,
//! `/paiements/recus/*`, `/paiements/mes-recus`. Le serveur décide de tout (droits, verrou du compte, plafond des espèces,
//! remise en banque) ; l'écran affiche et relaie.

mod famille;
mod modele;

pub use famille::{PageMesRecus, ADRESSE_MES_RECUS};

use ent_types::paiements_reglement::{
    AnnulerReglementBody, EncaisserBody, RecuDto, ReglementListeDto, SerieBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros, MOYENS};
use crate::modules::finances_comptes::{ComptesPayeurs, FoyersPayeurs};
use crate::noyau::cle_envoi::CleEnvoi;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    analyser_serie, empreinte_courte, libelle_annulation, libelle_nature, parts_designees,
    resume_serie, ton_annulation,
};

pub const ADRESSE_REGLEMENTS: &str = "/web/reglements";

#[component]
pub fn PageReglements() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Règlements"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Règlements, reçus et quittances".to_string()
            sous_titre="Saisir un règlement, l'imputer, remettre le reçu ; annuler par contre-passation motivée.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let recu_affiche = RwSignal::new(None::<Vec<RecuDto>>);
    let rendu = Callback::new(move |c: FoyersPayeurs| {
        // Changement de payeur : le reçu du précédent ne reste pas à l'écran.
        recu_affiche.set(None);
        // Au guichet : le seul foyer du payeur présent ; la saisie en série et la liste entière sont à la comptabilité.
        let perimetre = c.foyers.first().filter(|_| c.guichet).map(|f| f.0);
        view! {
            <FormReglement comptes=c.clone() version=version recu_affiche=recu_affiche/>
            {(!c.guichet).then(|| view! { <FormSerie foyers=c.foyers version=version/> })}
            <PanneauRecus recus=recu_affiche/>
            <ListeReglements foyer=perimetre version=version recu_affiche=recu_affiche/>
        }
        .into_any()
    });
    view! { <ComptesPayeurs rendu=rendu/> }
}

#[component]
fn FormReglement(
    comptes: FoyersPayeurs,
    version: RwSignal<u32>,
    recu_affiche: RwSignal<Option<Vec<RecuDto>>>,
) -> impl IntoView {
    let foyer = RwSignal::new(comptes.initial());
    let guichet = comptes.guichet;
    let moyen = RwSignal::new("cheque".to_string());
    let montant = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let tiers = RwSignal::new(String::new());
    let designations = RwSignal::new(Vec::<(Uuid, RwSignal<String>)>::new());
    // Clé d'idempotence : stable tant que l'envoi n'a pas réussi (double clic, nouvel essai), renouvelée après un succès.
    let cle = CleEnvoi::nouvelle();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        cle.renouveler();
        version.update(|v| *v += 1);
    }));
    let compte = LocalResource::new(move || {
        // Le détail des pièces est à la comptabilité : au guichet, le règlement solde les plus anciennes d'abord.
        let f = Uuid::parse_str(&foyer.get()).ok().filter(|_| !guichet);
        async move {
            match f {
                Some(id) => session::client().compte_foyer(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    // Venu d'une enveloppe comptée à l'accueil (`?enveloppe=…`) : le moyen et le montant compté sont repris, et le règlement
    // enregistré est relié à l'enveloppe (caisse de guichet, migration 6996).
    let q = use_query_map();
    let enveloppe_id = Memo::new(move |_| {
        q.get()
            .get("enveloppe")
            .and_then(|v| Uuid::parse_str(&v).ok())
    });
    // Enveloppe déjà reliée depuis cette page : le règlement suivant ne lui est pas rattaché.
    let deja_reliee = RwSignal::new(None::<Uuid>);
    let enveloppe = LocalResource::new(move || {
        let id = enveloppe_id.get();
        async move {
            match id {
                Some(id) => Ok(session::client()
                    .gch_enveloppes()
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .find(|e| {
                        e.id == id && e.statut == "receptionnee" && e.reglement_id.is_none()
                    })),
                None => Err(()),
            }
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(Some(e))) = enveloppe.get() {
            if e.moyen != "autre" {
                moyen.set(e.moyen.clone());
            }
            if let Some(c) = e.montant_compte_centimes {
                montant.set(
                    euros(c)
                        .trim_end_matches('\u{a0}')
                        .trim_end_matches('€')
                        .trim()
                        .to_string(),
                );
            }
        }
    });
    let options = comptes.options();
    let enregistrer = Callback::new(move |_| {
        let Ok(foyer_id) = Uuid::parse_str(&foyer.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Choisissez le foyer du règlement.".into()));
        };
        let montant_centimes = match centimes_depuis_saisie(&montant.get_untracked()) {
            Ok(c) => c,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let saisies: Vec<(Uuid, String)> = designations
            .get_untracked()
            .into_iter()
            .map(|(id, s)| (id, s.get_untracked()))
            .collect();
        let imputations = match parts_designees(&saisies) {
            Ok(v) => (!v.is_empty()).then_some(v),
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let texte = |s: RwSignal<String>| {
            let t = s.get_untracked();
            (!t.trim().is_empty()).then_some(t)
        };
        let b = EncaisserBody {
            foyer_id,
            moyen: moyen.get_untracked(),
            montant_centimes,
            recu_le: None,
            reference: texte(reference),
            payeur_libelle: texte(tiers),
            imputations,
            cle_idempotence: cle.courante().map(|c| format!("{foyer_id}-{c}")),
        };
        let a_relier = enveloppe
            .get_untracked()
            .and_then(Result::ok)
            .flatten()
            .map(|e| e.id)
            .filter(|id| deja_reliee.get_untracked() != Some(*id));
        ecriture.lancer(async move {
            let e = session::client().reglement_encaisser(&b).await?;
            if let Some(eid) = a_relier {
                // La clé d'envoi n'est pas renouvelée si le lien échoue : renvoyer rejoue le même règlement puis le lien.
                session::client()
                    .gch_relier_enveloppe(eid, e.reglement_id)
                    .await
                    .map_err(|err| ApiError::Conflit(format!("règlement enregistré, mais non relié à l'enveloppe ({err}) ; renvoyez pour réessayer le lien")))?;
                deja_reliee.set(Some(eid));
            }
            let mut recus = vec![e.recu.clone()];
            recus.extend(e.quittances.iter().cloned());
            recu_affiche.set(Some(recus));
            Ok(format!(
                "Règlement de {} enregistré, reçu {}{}{}.",
                euros(e.montant_centimes),
                e.recu.numero,
                if e.quittances.is_empty() {
                    String::new()
                } else {
                    format!(", {} quittance(s)", e.quittances.len())
                },
                if e.non_impute_centimes > 0 {
                    format!(" ; {} au crédit du foyer", euros(e.non_impute_centimes))
                } else {
                    String::new()
                }
            ))
        });
    });
    view! {
        <section class="pile carte" aria-labelledby="reg-nouveau">
            <h2 id="reg-nouveau" class="vs-section-titre">"Saisir un règlement"</h2>
            {move || match (enveloppe_id.get(), enveloppe.get()) {
                (Some(id), _) if deja_reliee.get() == Some(id) => view! {
                    <Alerte niveau=Niveau::Info titre="Enveloppe reliée à son règlement : le prochain règlement saisi ici s'enregistre seul."/>
                }.into_any(),
                (Some(_), Some(Ok(Some(e)))) => view! {
                    <Alerte niveau=Niveau::Info titre=format!(
                        "Règlement de l'enveloppe n° {} : {} comptés ; le moyen et le montant sont repris.",
                        e.numero_recu,
                        euros(e.montant_compte_centimes.unwrap_or(e.montant_declare_centimes))
                    )/>
                }.into_any(),
                (Some(_), Some(_)) => view! {
                    <Alerte niveau=Niveau::Avertissement titre="Enveloppe introuvable, pas encore comptée ou déjà réglée : le règlement s'enregistre seul."/>
                }.into_any(),
                _ => ().into_any(),
            }}
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); enregistrer.run(()); }>
                <Selection id="reg-foyer" libelle="Foyer payeur" valeur=foyer options=options requis=true/>
                <Selection id="reg-moyen" libelle="Moyen" valeur=moyen
                    options=MOYENS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
                <ChampTexte id="reg-montant" libelle="Montant reçu" valeur=montant inputmode="decimal" requis=true/>
                <ChampTexte id="reg-ref" libelle="Référence (n° de chèque, virement…)" valeur=reference/>
                <ChampTexte id="reg-tiers" libelle="Payé par un tiers (nom, facultatif)" valeur=tiers/>
                {move || match compte.get() {
                    Some(Ok(Some(c))) => {
                        let ouvertes: Vec<_> = c.factures.into_iter().filter(|f| f.reste_centimes > 0 && f.type_piece == "facture").collect();
                        let lignes: Vec<(Uuid, RwSignal<String>)> = ouvertes.iter().map(|f| (f.id, RwSignal::new(String::new()))).collect();
                        designations.set(lignes.clone());
                        if ouvertes.is_empty() {
                            view! { <p class="texte-attenue">"Aucune pièce à régler : le montant ira au crédit du foyer."</p> }.into_any()
                        } else {
                            view! {
                                <fieldset class="pile">
                                    <legend>"Imputation (facultatif)"</legend>
                                    <p class="texte-attenue">"Sans désignation, le règlement solde les plus anciennes pièces d'abord. Indiquez un montant pour imputer d'abord sur une pièce précise."</p>
                                    {ouvertes.into_iter().zip(lignes).map(|(f, (_, s))| view! {
                                        <ChampTexte id=format!("reg-imp-{}", f.id)
                                            libelle=format!("{} — reste dû {}", f.numero, euros(f.reste_centimes))
                                            valeur=s inputmode="decimal"/>
                                    }).collect_view()}
                                </fieldset>
                            }.into_any()
                        }
                    }
                    Some(Err(e)) => view! { <Alerte niveau=Niveau::Avertissement titre=format!("Pièces du foyer indisponibles : {e}")/> }.into_any(),
                    _ => ().into_any(),
                }}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer et éditer le reçu"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn FormSerie(foyers: Vec<(Uuid, String)>, version: RwSignal<u32>) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let total = RwSignal::new(String::new());
    let erreurs = RwSignal::new(Vec::<String>::new());
    let exceptions = RwSignal::new(Vec::<String>::new());
    let cle = CleEnvoi::nouvelle();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let nouvelle_serie = Callback::new(move |_: ()| {
        cle.renouveler();
        texte.set(String::new());
        total.set(String::new());
        exceptions.set(Vec::new());
    });
    let confirmer = RwSignal::new(false);
    let foyers = StoredValue::new(foyers);
    let valider = Callback::new(move |_| {
        exceptions.set(Vec::new());
        match (
            analyser_serie(&texte.get_untracked(), &foyers.get_value()),
            centimes_depuis_saisie(&total.get_untracked()),
        ) {
            (Ok(_), Ok(_)) => {
                erreurs.set(Vec::new());
                confirmer.set(true);
            }
            (l, t) => {
                let mut e = l.err().unwrap_or_default();
                if let Err(m) = t {
                    e.push(format!("Total du bordereau : {m}"));
                }
                erreurs.set(e);
            }
        }
    });
    view! {
        <details class="pile carte">
            <summary>"Chèques en série (septembre)"</summary>
            <p class="texte-attenue">"Une ligne par chèque : foyer ; montant ; n° de chèque ; tireur (facultatif). Le total saisi doit être celui du bordereau : sinon rien n'est enregistré."</p>
            <ChampTexte id="serie-total" libelle="Total du bordereau" valeur=total inputmode="decimal" requis=true/>
            <label class="champ" for="serie-texte">
                <span>"Chèques"</span>
                <textarea id="serie-texte" rows="8" prop:value=move || texte.get()
                    on:input=move |ev| texte.set(event_target_value(&ev))></textarea>
            </label>
            {move || {
                let e = erreurs.get();
                (!e.is_empty()).then(|| view! {
                    <Alerte niveau=Niveau::Erreur titre="Saisie à corriger".to_string()/>
                    <ul>{e.into_iter().map(|m| view! { <li>{m}</li> }).collect_view()}</ul>
                })
            }}
            {move || {
                let e = exceptions.get();
                (!e.is_empty()).then(|| view! {
                    <Alerte niveau=Niveau::Avertissement titre="File d'exceptions : ces chèques n'ont pas été enregistrés".to_string()/>
                    <ul>{e.into_iter().map(|m| view! { <li>{m}</li> }).collect_view()}</ul>
                    <p class="texte-attenue">"Corrigez ces lignes sans changer l'ordre ni retirer les autres, puis renvoyez : les chèques déjà enregistrés ne le seront pas deux fois."</p>
                    <Bouton variante=Variante::Secondaire on_click=nouvelle_serie>"Commencer une autre série"</Bouton>
                })
            }}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=valider>"Contrôler et enregistrer"</Bouton>
            <Confirmation ouvert=confirmer id="serie-confirmer" titre="Enregistrer cette série ?"
                message="Chaque chèque est enregistré, imputé et reçoit son reçu. Les lignes refusées restent en exception."
                libelle_confirmer="Enregistrer" on_confirmer=Callback::new(move |_| {
                    let foyers_ref = foyers.get_value();
                    let lignes = match analyser_serie(&texte.get_untracked(), &foyers_ref) { Ok(l) => l, Err(_) => return };
                    let Ok(tot) = centimes_depuis_saisie(&total.get_untracked()) else { return };
                    let b = SerieBody { total_bordereau_centimes: tot, recu_le: None, lignes, cle_idempotence: cle.courante().map(|c| c.to_string()) };
                    ecriture.lancer(async move {
                        let s = session::client().reglements_serie(&b).await?;
                        // Série entière : la suivante est une autre série. S'il reste des exceptions, la clé et la saisie sont gardées :
                        // on corrige les lignes refusées et on renvoie, les chèques déjà enregistrés sont reconnus.
                        if s.exceptions.is_empty() {
                            cle.renouveler();
                            texte.set(String::new());
                            total.set(String::new());
                        }
                        exceptions.set(s.exceptions.iter().map(|x| format!("Ligne {} : {}", x.rang, x.motif)).collect());
                        Ok(resume_serie(s.enregistres.len(), s.enregistres.iter().filter(|e| e.deja).count(), s.total_enregistre_centimes))
                    });
                })/>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

#[component]
fn ListeReglements(
    foyer: Option<Uuid>,
    version: RwSignal<u32>,
    recu_affiche: RwSignal<Option<Vec<RecuDto>>>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().reglements_liste(foyer).await }
    });
    let annuler_id = RwSignal::new(None::<Uuid>);
    view! {
        <section class="pile carte" aria-labelledby="reg-liste">
            <h2 id="reg-liste" class="vs-section-titre">"Derniers règlements"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des règlements…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="La liste des règlements est réservée à la comptabilité."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun règlement" message="Aucun règlement n'a encore été saisi."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="tableau-defilant"><table>
                        <caption class="sr-only">"Règlements récents"</caption>
                        <thead><tr>
                            <th scope="col">"Date"</th><th scope="col">"Foyer"</th><th scope="col">"Moyen"</th>
                            <th scope="col">"Montant"</th><th scope="col">"Reçu"</th><th scope="col">"État"</th><th scope="col">"Actions"</th>
                        </tr></thead>
                        <tbody>
                            {l.into_iter().map(|r| view! { <LigneReglement r=r recu_affiche=recu_affiche annuler_id=annuler_id/> }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any(),
            }}
            {move || annuler_id.get().map(|id| view! { <FormAnnulation id=id annuler_id=annuler_id version=version/> })}
        </section>
    }
}

#[component]
fn LigneReglement(
    r: ReglementListeDto,
    recu_affiche: RwSignal<Option<Vec<RecuDto>>>,
    annuler_id: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let id = r.id;
    let annule = r.annule.clone();
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let voir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let v = session::client().reglement_recus(id).await?;
            recu_affiche.set(Some(v));
            Ok("Reçu affiché ci-dessus.".to_string())
        });
    });
    let (libelle, ton) = match &annule {
        Some(n) => (libelle_annulation(n).to_string(), ton_annulation(true)),
        None if r.remis => ("Remis en banque".to_string(), TonEtat::Info),
        None => ("Enregistré".to_string(), ton_annulation(false)),
    };
    let peut_annuler = annule.is_none();
    let remis = r.remis;
    view! {
        <tr>
            <td>{r.recu_le.format("%d/%m/%Y").to_string()}</td>
            <th scope="row">{r.foyer.clone()}</th>
            <td>{r.moyen.clone()}{r.reference.clone().map(|x| format!(" {x}"))}</td>
            <td>{euros(r.montant_centimes)}</td>
            <td>{r.recu_numero.clone().unwrap_or_else(|| "—".into())}</td>
            <td><Badge libelle=libelle ton=ton/></td>
            <td>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=voir>"Voir le reçu"</Bouton>
                {peut_annuler.then(|| view! {
                    <Bouton variante=Variante::Secondaire
                        on_click=Callback::new(move |_| annuler_id.set(Some(id)))>
                        {if remis { "Chèque impayé…" } else { "Annuler…" }}
                    </Bouton>
                })}
            </td>
        </tr>
    }
}

#[component]
fn FormAnnulation(
    id: Uuid,
    annuler_id: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let nature = RwSignal::new("erreur_saisie".to_string());
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        annuler_id.set(None);
        version.update(|v| *v += 1);
    }));
    let envoyer = Callback::new(move |_| {
        let b = AnnulerReglementBody {
            nature: nature.get_untracked(),
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            let a = session::client().reglement_annuler(id, &b).await?;
            Ok(format!(
                "Règlement annulé, pièce {}{}.",
                a.recu.numero,
                if a.factures_rouvertes.is_empty() {
                    String::new()
                } else {
                    format!(
                        " ; {} pièce(s) à nouveau exigible(s)",
                        a.factures_rouvertes.len()
                    )
                }
            ))
        });
    });
    view! {
        <section class="pile" aria-label="Annuler un règlement">
            <h3>"Annuler un règlement"</h3>
            <p class="texte-attenue">"L'annulation est une contre-passation : rien n'est effacé, une pièce d'annulation est émise. Avant la remise en banque : erreur de saisie ; après : chèque impayé."</p>
            <Selection id="reg-ann-nature" libelle="Nature" valeur=nature
                options=vec![("erreur_saisie".to_string(), "Erreur de saisie (avant remise)".to_string()),
                             ("cheque_impaye".to_string(), "Chèque impayé (après remise)".to_string())]/>
            <ChampTexte id="reg-ann-motif" libelle="Motif (5 caractères au moins)" valeur=motif requis=true/>
            <div class="rangee">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Annuler ce règlement"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| annuler_id.set(None))>"Renoncer"</Bouton>
            </div>
            <Confirmation ouvert=confirmer id="reg-ann-confirmer" titre="Annuler ce règlement ?"
                message="Les pièces qu'il avait soldées redeviennent exigibles et le reçu est annulé par une pièce d'annulation."
                libelle_confirmer="Annuler le règlement" danger=true on_confirmer=envoyer/>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

/// Reçu, quittances ou pièces d'annulation : contenu stocké, empreinte, conformité.
#[component]
pub fn PanneauRecus(#[prop(into)] recus: Signal<Option<Vec<RecuDto>>>) -> impl IntoView {
    move || {
        recus.get().map(|v| {
            view! {
                <section class="pile carte" aria-label="Reçu">
                    <h2 class="vs-section-titre">"Reçu et quittances"</h2>
                    {v.into_iter().map(|r| view! { <CarteRecu r=r/> }).collect_view()}
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| imprimer())>"Imprimer"</Bouton>
                </section>
            }
        })
    }
}

#[cfg(feature = "hydrate")]
fn imprimer() {
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[cfg(not(feature = "hydrate"))]
fn imprimer() {}

#[component]
pub fn CarteRecu(r: RecuDto) -> impl IntoView {
    let nature = libelle_nature(&r.nature);
    view! {
        <article class="pile" aria-label=format!("{nature} {}", r.numero)>
            <h3>{format!("{nature} {}", r.numero)}</h3>
            <p>
                {euros(r.montant_centimes)}" — "{r.moyen.clone()}" — "{r.date_effet.format("%d/%m/%Y").to_string()}
                {r.payeur_libelle.clone().map(|p| format!(" — payé par {p}"))}
            </p>
            {(!r.lignes.is_empty()).then(|| view! {
                <ul aria-label="Pièces réglées">
                    {r.lignes.iter().map(|l| view! {
                        <li>{format!("{} : {} — reste dû {}", l.facture_numero, euros(l.montant_centimes), euros(l.reste_apres_centimes))}</li>
                    }).collect_view()}
                </ul>
            })}
            <p class="texte-attenue">
                "Empreinte "{empreinte_courte(&r.empreinte)}"… "
                {if r.conforme {
                    view! { <Badge libelle="Conforme".to_string() ton=TonEtat::Ok/> }.into_any()
                } else {
                    view! { <Badge libelle="Contenu altéré".to_string() ton=TonEtat::Mal/> }.into_any()
                }}
            </p>
        </article>
    }
}
