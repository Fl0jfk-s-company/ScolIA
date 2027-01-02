//! Relevés bancaires et rapprochement (socle 25, lots P5a et P5b) : `/web/rapprochement`, espace de la comptabilité.
//! Importer un relevé (camt.053, camt.054 ou CSV avec profil), rapprocher ce qui est **certain**, traiter la file
//! d'exceptions avec ses suggestions. Le serveur décide ; l'écran n'affiche jamais un IBAN complet.

pub mod modele;

use ent_types::paiements_banque::{ExceptionDto, LigneReleveDto, ReleveDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use modele::{
    composer_profil, compte_a_confirmer, effet_de_defaire, euros, format_depuis_nom, libelle_cible,
    libelle_format, libelle_raison, libelle_regle, resume_resultat, SaisieProfil,
};

pub const ADRESSE_RAPPROCHEMENT: &str = "/web/rapprochement";

/// Lit le texte du fichier choisi (relevé camt ou CSV). Hors navigateur : rien.
#[cfg(target_arch = "wasm32")]
async fn lire_texte(input: &web_sys::HtmlInputElement) -> Result<Option<(String, String)>, String> {
    let Some(fichier) = input.files().and_then(|l| l.get(0)) else {
        return Ok(None);
    };
    if fichier.size() > 12.0 * 1024.0 * 1024.0 {
        return Err("Ce fichier dépasse 12 Mo.".into());
    }
    let valeur = wasm_bindgen_futures::JsFuture::from(fichier.text())
        .await
        .map_err(|_| "Ce fichier n'a pas pu être lu.".to_string())?;
    let texte = valeur
        .as_string()
        .ok_or_else(|| "Ce fichier n'est pas un texte.".to_string())?;
    Ok(Some((fichier.name(), texte)))
}

#[cfg(not(target_arch = "wasm32"))]
async fn lire_texte(
    _input: &web_sys::HtmlInputElement,
) -> Result<Option<(String, String)>, String> {
    Ok(None)
}

#[component]
pub fn PageRapprochement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let releves = LocalResource::new(move || {
        version.get();
        async { session::client().releves_bancaires().await }
    });
    let profils = LocalResource::new(move || {
        version.get();
        async { session::client().profils_import().await }
    });
    let exceptions = LocalResource::new(move || {
        version.get();
        async { session::client().exceptions_bancaires().await }
    });
    let etat = LocalResource::new(move || {
        version.get();
        async { session::client().etat_rapprochement(None).await }
    });
    let format = RwSignal::new("camt".to_string());
    // Mémo : rechoisir un fichier CSV ne vide pas un profil en cours de saisie.
    let est_csv = Memo::new(move |_| format.get() == "csv");
    let profil = RwSignal::new(String::new());
    let contenu = RwSignal::new(String::new());
    let nom_fichier = RwSignal::new(String::new());
    let erreur_fichier = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let bandeau = RwSignal::new(None::<String>);
    // Compte inconnu du serveur : la phrase à lire, et la case à cocher avant de renvoyer le même fichier.
    let compte_inconnu = RwSignal::new(None::<String>);
    let compte_verifie = RwSignal::new(false);

    let choisir = move |_| {
        // Un autre fichier : la confirmation donnée pour le précédent ne vaut plus.
        compte_inconnu.set(None);
        compte_verifie.set(false);
        contenu.set(String::new());
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_texte(&input).await {
                Ok(Some((nom, texte))) => {
                    erreur_fichier.set(None);
                    format.set(format_depuis_nom(&nom).to_string());
                    nom_fichier.set(nom);
                    contenu.set(texte);
                }
                Ok(None) => {
                    nom_fichier.set(String::new());
                    contenu.set(String::new());
                }
                Err(m) => {
                    contenu.set(String::new());
                    erreur_fichier.set(Some(m));
                }
            }
        });
    };
    let importer = move |compte_confirme: bool| {
        let (f, c, p) = (
            format.get_untracked(),
            contenu.get_untracked(),
            profil.get_untracked(),
        );
        if c.trim().is_empty() {
            erreur_fichier.set(Some("Choisissez d'abord un fichier de relevé.".into()));
            return;
        }
        let profil_id = Uuid::parse_str(p.trim()).ok();
        if f == "csv" && profil_id.is_none() {
            erreur_fichier.set(Some("Un CSV demande un profil d'import.".into()));
            return;
        }
        erreur_fichier.set(None);
        ecriture.lancer(async move {
            let r = match session::client()
                .releve_importer(&f, &c, profil_id, compte_confirme)
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    return Err(match compte_a_confirmer(&e) {
                        Some(phrase) => {
                            compte_verifie.set(false);
                            compte_inconnu.set(Some(phrase));
                            ApiError::Conflit(
                                "rien n'est importé, le compte bancaire est à confirmer".into(),
                            )
                        }
                        None => e,
                    })
                }
            };
            compte_inconnu.set(None);
            Ok(if r.lignes_nouvelles == 0 {
                "Ce relevé était déjà importé : aucune ligne nouvelle.".to_string()
            } else {
                format!(
                    "Relevé importé : {} ligne(s) nouvelle(s).",
                    r.lignes_nouvelles
                )
            })
        });
    };
    let rapprocher = move || {
        ecriture.lancer(async move {
            let r = session::client().rapprocher(None).await?;
            let liees = r.examinees - r.exceptions;
            let m = resume_resultat(r.examinees, liees, r.exceptions, r.taux_auto_pct);
            bandeau.set(Some(m.clone()));
            Ok(m)
        });
    };
    view! {
        <Title text="Relevés bancaires et rapprochement"/>
        <EnTetePage titre="Relevés bancaires et rapprochement"
            sous_titre="La banque fait foi : on rapproche ce qui est certain, la comptabilité décide du reste".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || bandeau.get().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
        {move || etat.get().and_then(Result::ok).map(|e| view! {
            <p class="texte-attenue">
                {format!("Mois en cours : {} ligne(s), {} rapprochée(s) automatiquement ({} %), {} à traiter.",
                    e.lignes, e.rapprochees_auto, e.taux_auto_pct, e.exceptions)}
            </p>
        })}
        <section class="pile carte" aria-labelledby="rel-import">
            <h2 id="rel-import" class="vs-section-titre">"Importer un relevé"</h2>
            <p>"Un relevé déjà importé est reconnu et ignoré. Un fichier tronqué ou incohérent est refusé en entier."</p>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="rel-fichier">"Fichier (camt.053, camt.054 ou CSV)"</label>
                <input id="rel-fichier" class="ui-champ__controle" type="file" accept=".xml,.csv,.txt,.camt" node_ref=champ on:change=choisir/>
                {move || erreur_fichier.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                {move || (!nom_fichier.get().is_empty()).then(|| view! { <p class="ui-champ__aide">{format!("Fichier choisi : {}", nom_fichier.get())}</p> })}
            </div>
            <Selection id="rel-format" libelle="Format"
                valeur=format
                options=vec![("camt".to_string(), "camt.053 / camt.054 (XML)".to_string()), ("csv".to_string(), "CSV de la banque".to_string())]/>
            {move || (format.get() == "csv").then(|| {
                let mut options = vec![(String::new(), "Choisir un profil d'import".to_string())];
                if let Some(Ok(l)) = profils.get() {
                    options.extend(l.into_iter().map(|p| (p.id.to_string(), p.nom)));
                }
                view! { <Selection id="rel-profil" libelle="Profil d'import" valeur=profil options=options/> }
            })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| importer(false))>"Importer le relevé"</Bouton>
            {move || compte_inconnu.get().map(|phrase| view! {
                <Alerte niveau=Niveau::Avertissement titre="Compte bancaire à confirmer">
                    <p>{phrase}</p>
                    <p>"Vérifiez qu'il s'agit bien d'un compte de l'établissement et non d'un fichier reçu par erreur. Une fois confirmé, il ne sera plus demandé."</p>
                </Alerte>
                <Case id="rel-compte-verifie" libelle="J'ai vérifié : ce compte est bien celui de l'établissement" coche=compte_verifie/>
                <Bouton variante=Variante::Primaire
                    desactive=Signal::derive(move || ecriture.en_cours.get() || !compte_verifie.get())
                    on_click=Callback::new(move |_| importer(true))>"Confirmer le compte et importer"</Bouton>
            })}
        </section>
        {move || est_csv.get().then(|| view! { <NouveauProfil ecriture=ecriture/> })}
        <section class="pile carte" aria-labelledby="rel-rapproche">
            <h2 id="rel-rapproche" class="vs-section-titre">"Rapprochement"</h2>
            <p>"Prélèvements (identifiant de bout en bout), virements qui citent une pièce pour son montant exact, règlements saisis, frais bancaires. Rien n'est imputé sans certitude."</p>
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| rapprocher())>"Rapprocher ce qui est certain"</Bouton>
        </section>
        <section class="pile carte" aria-labelledby="rel-liste">
            <h2 id="rel-liste" class="vs-section-titre">"Relevés importés"</h2>
            {move || match releves.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des relevés…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <ent_web_ui::AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| releves.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun relevé" message="Importez un premier relevé pour commencer."/> }.into_any(),
                Some(Ok(l)) => view! { <TableauReleves releves=l/> }.into_any(),
            }}
        </section>
        {move || releves.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <Rapprochees releves=l version=version ecriture=ecriture/>
        })}
        <section class="pile carte" aria-labelledby="rel-exceptions">
            <h2 id="rel-exceptions" class="vs-section-titre">"À traiter"</h2>
            {move || match exceptions.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des exceptions…"/> }.into_any(),
                Some(Err(_)) => ().into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à traiter" message="Toutes les lignes de relevé sont rapprochées."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|e| view! { <LigneException exception=e ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn TableauReleves(releves: Vec<ReleveDto>) -> impl IntoView {
    view! {
        <div class="fin-defilement" role="region" aria-label="Tableau des relevés" tabindex="0">
        <table class="ui-tableau">
            <caption class="visuellement-cache">"Relevés bancaires importés"</caption>
            <thead><tr>
                <th scope="col">"Période"</th><th scope="col">"Format"</th><th scope="col">"Compte"</th>
                <th scope="col">"Lignes"</th><th scope="col">"Crédits"</th><th scope="col">"Débits"</th><th scope="col">"Reste à traiter"</th>
            </tr></thead>
            <tbody>
                {releves.into_iter().map(|r| view! {
                    <tr>
                        <td>{format!("{} → {}", r.du.format("%d/%m/%Y"), r.au.format("%d/%m/%Y"))}</td>
                        <td>{libelle_format(&r.format)}{r.numero.clone().map(|n| format!(" n° {n}"))}</td>
                        <td>{r.compte_masque.clone().unwrap_or_else(|| "—".into())}</td>
                        <td>{r.nb_lignes}</td>
                        <td>{euros(r.total_credits_centimes)}</td>
                        <td>{euros(-r.total_debits_centimes)}</td>
                        <td>{if r.nb_exceptions == 0 {
                            view! { <Badge libelle="Tout rapproché".to_string() ton=TonEtat::Ok/> }.into_any()
                        } else {
                            view! { <Badge libelle=format!("{} à traiter", r.nb_exceptions) ton=TonEtat::Avertissement/> }.into_any()
                        }}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
        </div>
    }
}

/// Rapprochements déjà faits d'un relevé, avec le moyen de défaire celui qui est faux.
#[component]
fn Rapprochees(
    releves: Vec<ReleveDto>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir un relevé".to_string()))
            .chain(releves.iter().map(|r| {
                (
                    r.id.to_string(),
                    format!(
                        "{} → {}{}",
                        r.du.format("%d/%m/%Y"),
                        r.au.format("%d/%m/%Y"),
                        r.numero
                            .clone()
                            .map(|n| format!(" (n° {n})"))
                            .unwrap_or_default()
                    ),
                )
            }))
            .collect();
    let choisi = RwSignal::new(String::new());
    let lignes = LocalResource::new(move || {
        version.get();
        let id = Uuid::parse_str(&choisi.get()).ok();
        async move {
            match id {
                Some(id) => session::client()
                    .releve_lignes_rapprochees(id)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="pile carte" aria-labelledby="rel-faits">
            <h2 id="rel-faits" class="vs-section-titre">"Rapprochements faits"</h2>
            <p>"Un rapprochement faux se défait avec un motif. Rien n'est effacé, et la ligne revient dans « À traiter »."</p>
            <Selection id="rel-faits-releve" libelle="Relevé" valeur=choisi options=options/>
            {move || match lignes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des rapprochements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Rien de rapproché" message="Aucune ligne de ce relevé n'est rapprochée."/> }.into_any(),
                Some(Ok(Some(l))) => l.into_iter().map(|l| view! { <LigneRapprochee ligne=l ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneRapprochee(ligne: LigneReleveDto, ecriture: Ecriture) -> impl IntoView {
    let Some(r) = ligne.rapprochement.clone() else {
        return ().into_any();
    };
    let id = r.id;
    let motif = RwSignal::new(String::new());
    let effet = effet_de_defaire(&r.objet_type, &r.regle, r.ecriture_id.is_some());
    view! {
        <article class="pile carte" aria-label=format!("Rapprochement du {}", ligne.date_operation.format("%d/%m/%Y"))>
            <h3 class="vs-section-titre">{format!("{} — {}", ligne.date_operation.format("%d/%m/%Y"), euros(ligne.montant_centimes))}</h3>
            <p>{ligne.libelle.clone()}</p>
            <p class="texte-attenue">{format!("Rapproché à : {} ({})", libelle_cible(&r.objet_type), libelle_regle(&r.regle))}</p>
            {match effet {
                None => view! { <p class="texte-attenue">"Un prélèvement se traite dans les incidents de prélèvement."</p> }.into_any(),
                Some(effet) => view! {
                    <details>
                        <summary>"Défaire ce rapprochement"</summary>
                        <p>{effet}</p>
                        <ChampTexte id=format!("rel-def-{id}") libelle="Motif (5 caractères au moins)".to_string() valeur=motif/>
                        <Bouton variante=Variante::Secondaire
                            desactive=Signal::derive(move || ecriture.en_cours.get() || motif.get().trim().chars().count() < 5)
                            on_click=Callback::new(move |_| {
                                let m = motif.get_untracked().trim().to_string();
                                ecriture.lancer(async move {
                                    session::client().rapprochement_annuler(id, &m).await?;
                                    Ok("Rapprochement défait : la ligne est revenue dans « À traiter ».".to_string())
                                });
                            })>"Défaire"</Bouton>
                    </details>
                }.into_any(),
            }}
        </article>
    }
    .into_any()
}

#[component]
fn LigneException(exception: ExceptionDto, ecriture: Ecriture) -> impl IntoView {
    let ligne = exception.ligne;
    let id = ligne.id;
    let motif = RwSignal::new(String::new());
    let debit = ligne.montant_centimes < 0;
    let affecter = move |cible: &'static str, objet: Option<Uuid>, message: &'static str| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            let t = m.trim().to_string();
            let motif = if t.is_empty() { None } else { Some(t.as_str()) };
            session::client()
                .ligne_affecter(id, cible, objet, motif)
                .await?;
            Ok(message.to_string())
        });
    };
    view! {
        <article class="pile carte" aria-label=format!("Ligne du {}", ligne.date_operation.format("%d/%m/%Y"))>
            <h3 class="vs-section-titre">
                {format!("{} — {}", ligne.date_operation.format("%d/%m/%Y"), euros(ligne.montant_centimes))}
                " "<Badge libelle=libelle_raison(&exception.raison).to_string() ton=TonEtat::Avertissement/>
            </h3>
            <p>{ligne.libelle.clone()}</p>
            {ligne.contrepartie_nom.clone().map(|n| view! { <p class="texte-attenue">{format!("Contrepartie : {n}")}</p> })}
            {ligne.motif_retour.clone().map(|m| view! { <p class="texte-attenue">{format!("Motif de retour : {m}")}</p> })}
            <p class="texte-attenue">{exception.explication.clone()}</p>
            {exception.suggestions.into_iter().map(|s| {
                let cible = match s.cible.as_str() {
                    "facture" => "facture",
                    "remise" => "remise",
                    _ => "reglement",
                };
                let (objet, label) = (s.objet_id, s.libelle.clone());
                view! {
                    <div class="rangee">
                        <span>{label}" — "<em>{s.raison.clone()}</em></span>
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| affecter(cible, Some(objet), "Ligne rapprochée."))>"Rapprocher"</Bouton>
                    </div>
                }
            }).collect_view()}
            {debit.then(|| view! {
                <p class="texte-attenue">
                    "Paiement à un fournisseur ? Il se rapproche du lot de paiement dans la "
                    <a href=crate::noyau::navigation::TRESORERIE>"Trésorerie"</a>
                    " (Banque et rapprochement), pas ici."
                </p>
            })}
            <ChampTexte id=format!("rel-motif-{id}") libelle="Motif (obligatoire pour « autre »)".to_string() valeur=motif requis=false/>
            <div class="rangee">
                {debit.then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| affecter("frais_bancaires", None, "Frais bancaires rapprochés."))>"Frais bancaires"</Bouton>
                })}
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| affecter("autre", None, "Ligne affectée."))>"Autre (avec motif)"</Bouton>
            </div>
            <p class="texte-attenue">{format!("Règle : {}", libelle_regle("manuel"))}</p>
        </article>
    }
}

/// Création d'un profil d'import CSV : l'établissement décrit une fois les colonnes du fichier de sa banque.
#[component]
fn NouveauProfil(ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let separateur = RwSignal::new(";".to_string());
    let entete = RwSignal::new(true);
    let format_date = RwSignal::new("jj/mm/aaaa".to_string());
    let decimal = RwSignal::new(",".to_string());
    let date = RwSignal::new("1".to_string());
    let libelle = RwSignal::new("2".to_string());
    let montant = RwSignal::new("3".to_string());
    let debit = RwSignal::new(String::new());
    let credit = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details class="carte pile">
            <summary>"Décrire le CSV de ma banque (nouveau profil d'import)"</summary>
            <p class="texte-attenue">"Numérotez les colonnes à partir de 1. Le montant est soit une colonne signée, soit deux colonnes débit et crédit."</p>
            <ChampTexte id="rel-p-nom" libelle="Nom du profil" valeur=nom requis=true/>
            <Selection id="rel-p-sep" libelle="Séparateur" valeur=separateur
                options=vec![(";".to_string(), "Point-virgule".to_string()), (",".to_string(), "Virgule".to_string()),
                    ("\t".to_string(), "Tabulation".to_string()), ("|".to_string(), "Barre verticale".to_string())]/>
            <Case id="rel-p-entete" libelle="La première ligne contient les titres de colonnes" coche=entete/>
            <Selection id="rel-p-fdate" libelle="Format des dates" valeur=format_date
                options=vec![("jj/mm/aaaa".to_string(), "jj/mm/aaaa".to_string()), ("aaaa-mm-jj".to_string(), "aaaa-mm-jj".to_string()),
                    ("jj/mm/aa".to_string(), "jj/mm/aa".to_string())]/>
            <Selection id="rel-p-dec" libelle="Séparateur décimal" valeur=decimal
                options=vec![(",".to_string(), "Virgule (12,50)".to_string()), (".".to_string(), "Point (12.50)".to_string())]/>
            <ChampTexte id="rel-p-date" libelle="Colonne de la date" valeur=date inputmode="numeric"/>
            <ChampTexte id="rel-p-lib" libelle="Colonne du libellé" valeur=libelle inputmode="numeric"/>
            <ChampTexte id="rel-p-mt" libelle="Colonne du montant signé" valeur=montant inputmode="numeric"
                aide="Laissez vide si la banque donne deux colonnes débit et crédit."/>
            <ChampTexte id="rel-p-deb" libelle="Colonne du débit" valeur=debit inputmode="numeric"/>
            <ChampTexte id="rel-p-cre" libelle="Colonne du crédit" valeur=credit inputmode="numeric"/>
            <ChampTexte id="rel-p-ref" libelle="Colonne de la référence (facultatif)" valeur=reference inputmode="numeric"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let sep = separateur.get_untracked();
                let corps = composer_profil(&SaisieProfil {
                    nom: &nom.get_untracked(), separateur: &sep, entete: entete.get_untracked(),
                    format_date: &format_date.get_untracked(), decimal: &decimal.get_untracked(),
                    date: &date.get_untracked(), libelle: &libelle.get_untracked(),
                    montant: &montant.get_untracked(), debit: &debit.get_untracked(),
                    credit: &credit.get_untracked(), reference: &reference.get_untracked(),
                });
                match corps {
                    Err(m) => erreur.set(Some(m)),
                    Ok(c) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let p = session::client().profil_import_creer(c).await?;
                            Ok(format!("Profil « {} » créé : choisissez-le ci-dessus.", p.nom))
                        });
                    }
                }
            })>"Enregistrer le profil"</Bouton>
        </details>
    }
}
