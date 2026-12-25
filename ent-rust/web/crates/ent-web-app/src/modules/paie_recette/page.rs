//! Page `/web/paie/recette` : importer le résultat du logiciel de référence, lire le tableau de conformité, expliquer les
//! écarts et clore ; reprendre les cumuls de l'année précédente. Le serveur revérifie droits et règles.

use chrono::Datelike;
use ent_types::paie_rh16::CalculPaieResumeDto;
use ent_types::paie_rh22::{ComparaisonDto, EcartDto, ReprendreCumulsBody};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    explication_valide, libelle_critere, libelle_etat_comparaison, lire_cumuls, lire_fichier,
    peut_clore, phrase_ecart, ratio, ton_comparaison,
};
use crate::modules::paie_variables::modele::{euros, libelle_mois_annee};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

#[component]
pub fn PageRecettePaie() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Recette parallèle de la paie"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Recette parallèle".to_string()
            sous_titre="Comparer le calcul de ScolIA au résultat du logiciel de paie de référence, au centime.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_voir_montants_paie() {
            view! { <Recette/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui lit ou lance les calculs de paie."/> }.into_any()
        }}
    }
}

fn mois_calcul(c: &CalculPaieResumeDto) -> String {
    chrono::NaiveDate::from_ymd_opt(c.annee, c.mois.clamp(1, 12) as u32, 1)
        .map(libelle_mois_annee)
        .unwrap_or_else(|| format!("{}/{}", c.mois, c.annee))
}

#[component]
fn Recette() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let moteur = use_droits_moteur();
    let calculs = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_calculs().await }
    });
    let calcul = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let fichier = RwSignal::new(String::new());
    let erreur_fichier = RwSignal::new(None::<String>);
    let choisie = RwSignal::new(None::<Uuid>);

    let importer = Callback::new(move |_| {
        let (c, s, f) = (
            calcul.get_untracked(),
            source.get_untracked(),
            fichier.get_untracked(),
        );
        let bulletins = match lire_fichier(&f) {
            Ok(b) => {
                erreur_fichier.set(None);
                b
            }
            Err(e) => {
                erreur_fichier.set(Some(e));
                return;
            }
        };
        ecriture.lancer(async move {
            let id: Uuid = c
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un calcul.".into()))?;
            if s.trim().chars().count() < 3 {
                return Err(ApiError::Invalide(
                    "Indiquez la source du fichier (logiciel et version).".into(),
                ));
            }
            let d = session::client()
                .paie_importer_officiel(id, s.trim(), bulletins)
                .await?;
            // Le calcul a pu changer pendant l'envoi : ne pas afficher la comparaison d'un autre.
            if calcul.get_untracked() == c {
                choisie.set(Some(d.comparaison.id));
            }
            Ok(format!(
                "Comparaison faite : {} écart(s) à examiner.",
                d.comparaison.ecarts_ouverts
            ))
        });
    });

    // Changer de calcul vide la comparaison affichée : elle appartient à l'ancien.
    Effect::new(move |avant: Option<String>| {
        let c = calcul.get();
        if avant.is_some_and(|a| a != c) {
            choisie.set(None);
        }
        c
    });

    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rh-section" aria-labelledby="rec-calculs">
            <h2 id="rec-calculs" class="vs-section-titre">"Calculs de ScolIA"</h2>
            {move || match calculs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des calculs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| calculs.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let utiles: Vec<CalculPaieResumeDto> = l.calculs.into_iter().filter(|c| c.etat != "annule").collect();
                    if utiles.is_empty() {
                        return view! { <EtatVide titre="Aucun calcul" message="Lancez d'abord le calcul de paie du mois : il sera comparé au résultat de référence."/> }.into_any();
                    }
                    let options: Vec<(String, String)> = utiles.iter().map(|c| (c.id.to_string(), format!("{} — {} ({} bulletins)", mois_calcul(c), c.employeur, c.nb_bulletins))).collect();
                    if calcul.get_untracked().is_empty() {
                        if let Some((id, _)) = options.first() { calcul.set(id.clone()); }
                    }
                    view! {
                        <Selection id="rec-calcul" libelle="Calcul à comparer" valeur=calcul options=options requis=true/>
                        <Liste calcul=calcul version=version choisie=choisie/>
                    }.into_any()
                }
            }}
        </section>
        {move || moteur.get().peut_calculer_paie().then(|| view! {
            <section class="rh-section" aria-labelledby="rec-import">
                <h2 id="rec-import" class="vs-section-titre">"Importer le résultat de référence"</h2>
                <p class="texte-attenue">"Une ligne « B » par bulletin : B;matricule;brut;net social;net imposable;PAS;net à payer. Puis une ligne « L » par rubrique : L;matricule;rubrique;base;part salarié;part patronale. Montants en euros (1234,56). Le fichier n'est pas conservé en clair : seules les valeurs comparées le sont."</p>
                <ChampTexte id="rec-source" libelle="Source (logiciel et version)" valeur=source requis=true/>
                <ZoneTexte id="rec-fichier" libelle="Contenu du fichier" valeur=fichier erreur=erreur_fichier requis=true/>
                <div class="rh-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=importer>"Importer et comparer"</Bouton>
                </div>
            </section>
        })}
        {move || choisie.get().map(|id| view! { <Detail id=id ecriture=ecriture version=version/> })}
        {move || moteur.get().peut_calculer_paie().then(|| view! { <Reprise ecriture=ecriture/> })}
    }
}

#[component]
fn Liste(
    calcul: RwSignal<String>,
    version: RwSignal<u32>,
    choisie: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let c = calcul.get();
        async move {
            match c.parse::<Uuid>() {
                Ok(id) => session::client().paie_comparaisons(id).await,
                Err(_) => Ok(vec![]),
            }
        }
    });
    view! {
        <h3 class="vs-section-titre">"Comparaisons de ce calcul"</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des comparaisons…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune comparaison" message="Importez le résultat de référence pour ce calcul."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="rh-liste">
                    {l.into_iter().map(|c: ComparaisonDto| {
                        let id = c.id;
                        let ton = ton_comparaison(&c);
                        view! {
                            <li class="rh-carte">
                                <strong>{c.source_libelle.clone()}</strong>
                                <Badge libelle=libelle_etat_comparaison(&c.etat).to_string() ton=ton/>
                                <span>{format!("{} écart(s) ouvert(s)", c.ecarts_ouverts)}</span>
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir le détail"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Detail(id: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_comparaison(id).await }
    });
    let ecart = RwSignal::new(None::<Uuid>);
    let texte = RwSignal::new(String::new());
    let expliquer = Callback::new(move |_| {
        let (Some(e), t) = (ecart.get_untracked(), texte.get_untracked()) else {
            return;
        };
        if !explication_valide(&t) {
            ecriture.erreur.set(Some(
                "Indiquez une explication de 10 à 500 caractères.".into(),
            ));
            return;
        }
        ecart.set(None);
        texte.set(String::new());
        ecriture.lancer(async move {
            session::client().paie_expliquer_ecart(e, t.trim()).await?;
            Ok("Écart expliqué.".to_string())
        });
    });
    let confirmer_cloture = RwSignal::new(false);
    let clore = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().paie_clore_comparaison(id).await?;
            Ok("Comparaison close.".to_string())
        });
    });
    view! {
        <Confirmation
            ouvert=confirmer_cloture
            id="rec-confirmer-cloture"
            titre="Clore la comparaison ?"
            message="La clôture est définitive : les explications ne pourront plus être complétées."
            libelle_confirmer="Clore"
            on_confirmer=clore
        />
        <section class="rh-section" aria-labelledby="rec-detail">
            <h2 id="rec-detail" class="vs-section-titre">"Tableau de conformité"</h2>
            {move || match detail.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la comparaison…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(d)) => {
                    let c = d.comparaison.clone();
                    let rapproches = c.bulletins_rapproches;
                    let peut = peut_clore(&c) && moteur.get().peut_valider_paie();
                    let ouverte = c.etat == "ouverte";
                    view! {
                        <ul class="rh-liste">
                            <li class="rh-carte">{format!("K-RH1 · net à payer identique : {}", ratio(c.k1_conformes, rapproches))}</li>
                            <li class="rh-carte">{format!("K-RH2 · lignes conformes (1 centime de tolérance) : {}", ratio(c.k2_conformes, c.k2_lignes))}</li>
                            <li class="rh-carte">{format!("K-RH3 · brut, net social, net imposable, PAS identiques : {}", ratio(c.k3_conformes, rapproches))}</li>
                            <li class="rh-carte">{format!("{} bulletin(s) de ScolIA, {} sans bulletin de référence, {} matricule(s) inconnu(s) de ScolIA", c.bulletins_scolia, c.bulletins_manquants, c.bulletins_quarantaine)}</li>
                        </ul>
                        {peut.then(|| view! {
                            <div class="rh-actions">
                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer_cloture.set(true))>"Clore la comparaison"</Bouton>
                            </div>
                        })}
                        {(ouverte && c.ecarts_ouverts > 0).then(|| view! { <p class="texte-attenue">"La clôture n'est possible qu'une fois chaque écart expliqué."</p> })}
                        {if d.ecarts.is_empty() {
                            view! { <EtatVide titre="Aucun écart" message="Le calcul de ScolIA et le résultat de référence concordent."/> }.into_any()
                        } else {
                            view! {
                                <h3 class="vs-section-titre">"Écarts"</h3>
                                <ul class="rh-liste">
                                    {d.ecarts.into_iter().map(|e: EcartDto| {
                                        let eid = e.id;
                                        let ouvert = e.etat == "ouvert";
                                        let peut_expliquer = ouvert && ouverte && moteur.get().peut_valider_paie();
                                        let (lib_etat, ton_etat) = if ouvert {
                                            ("À expliquer", TonEtat::Avertissement)
                                        } else {
                                            ("Expliqué", TonEtat::Ok)
                                        };
                                        view! {
                                            <li class="rh-carte">
                                                <strong>{format!("Matricule {} · {}", e.matricule, libelle_critere(&e.critere))}</strong>
                                                <span>{e.champ.clone()}</span>
                                                <span>{format!("ScolIA : {} · référence : {} · écart {}",
                                                    e.valeur_scolia.map(euros).unwrap_or_else(|| "—".into()),
                                                    e.valeur_officielle.map(euros).unwrap_or_else(|| "—".into()),
                                                    phrase_ecart(e.ecart_centimes))}</span>
                                                <Badge libelle=lib_etat.to_string() ton=ton_etat/>
                                                {e.explication.clone().map(|x| view! { <p>{x}</p> })}
                                                {peut_expliquer.then(|| view! {
                                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecart.set(Some(eid)))>"Expliquer"</Bouton>
                                                })}
                                            </li>
                                        }
                                    }).collect_view()}
                                </ul>
                            }.into_any()
                        }}
                    }.into_any()
                }
            }}
        </section>
        {move || ecart.get().map(|_| view! {
            <section class="rh-section rh-confirmation" aria-label="Expliquer l'écart">
                <strong>"Expliquer cet écart"</strong>
                <p>"Une explication par écart, non modifiable ensuite (10 à 500 caractères) : cause constatée et décision."</p>
                <ZoneTexte id="rec-explication" libelle="Explication" valeur=texte requis=true/>
                <div class="rh-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=expliquer>"Enregistrer l'explication"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecart.set(None))>"Renoncer"</Bouton>
                </div>
            </section>
        })}
    }
}

#[component]
fn Reprise(ecriture: Ecriture) -> impl IntoView {
    let annee = RwSignal::new(a_paris(chrono::Utc::now()).year().to_string());
    let fichier = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let reprendre = Callback::new(move |_| {
        let cumuls = match lire_cumuls(&fichier.get_untracked()) {
            Ok(c) => {
                erreur.set(None);
                c
            }
            Err(e) => {
                erreur.set(Some(e));
                return;
            }
        };
        let a = annee.get_untracked();
        ecriture.lancer(async move {
            let annee: i32 = a
                .trim()
                .parse()
                .map_err(|_| ApiError::Invalide("Année invalide.".into()))?;
            let r = session::client()
                .paie_reprendre_cumuls(&ReprendreCumulsBody { annee, cumuls })
                .await?;
            Ok(format!("{} cumul(s) repris pour {}.", r.reprises, r.annee))
        });
    });
    let confirmer_reprise = RwSignal::new(false);
    // Le fichier est contrôlé avant de demander confirmation.
    let demander = Callback::new(move |_| match lire_cumuls(&fichier.get_untracked()) {
        Ok(_) => {
            erreur.set(None);
            confirmer_reprise.set(true);
        }
        Err(e) => erreur.set(Some(e)),
    });
    view! {
        <Confirmation
            ouvert=confirmer_reprise
            id="rec-confirmer-reprise"
            titre="Reprendre ces cumuls ?"
            message="Les cumuls sont écrits sur les salariés pour l'année indiquée et serviront aux prochains bulletins. Vérifiez l'année et le fichier."
            libelle_confirmer="Reprendre les cumuls"
            on_confirmer=reprendre
        />
        <section class="rh-section" aria-labelledby="rec-cumuls">
            <h2 id="rec-cumuls" class="vs-section-titre">"Reprendre les cumuls de l'année"</h2>
            <p class="texte-attenue">"Pour un démarrage en cours d'année : une ligne par cumul, matricule;code;montant en euros. Refusé pour un salarié dont un bulletin de l'année est déjà validé."</p>
            <ChampTexte id="rec-annee" libelle="Année" valeur=annee genre="number" requis=true/>
            <ZoneTexte id="rec-cumuls-fichier" libelle="Cumuls à reprendre" valeur=fichier erreur=erreur requis=true/>
            <div class="rh-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=demander>"Reprendre les cumuls"</Bouton>
            </div>
        </section>
    }
}
